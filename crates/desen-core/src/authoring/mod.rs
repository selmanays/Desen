//! A versioned, in-memory boundary over the existing document and editor.
//!
//! [`Session::handle_json`] accepts one request and returns one JSON response;
//! transports retain a session across requests. It never reads or writes a
//! file, account or history. Protocol details are in this module's `wire.rs`.
//! Accepted commands use `run-command` or `run-commands` unchanged. Revision
//! guards protect the document and the command's page/selection context.
//! `review` judges the change accepted since `open` with [`review()`], from
//! the session's [`Provenance`]: the document `open` read and how every
//! accepted edit since moved its identities. A host may give `open` a
//! [`WorkScope`]; every candidate is then judged by `scope_allows`, with
//! the identity moves of the transaction that made it, before it is
//! previewed or accepted, and the session cannot be opened again. The
//! session's `options` offer only the choices that function admits.
//! `outline` and `subtree` are bounded reads of the accepted document.
//! Accepted transactions close into verified checkpoints of runnable
//! documents whose files `open` reads again, which `changes` reads and
//! `change-set` composes from the journal's base (`changes.rs`);
//! [`Session::change_set_files`] gives a host that writes the change set
//! the files of its end, and [`Session::acknowledge`] tells the session
//! what the host durably stored, which the journal then no longer holds.
//! A transaction the journal could not hold is refused before it is
//! accepted. A host offers
//! the session's methods as one [`Methods`] value ([`Session::offer`]):
//! `capabilities` lists them, and a request for another method of the
//! protocol is refused before it runs. A host that opened the document
//! itself offers no `open`.

mod builder;
mod changes;
mod options;
mod outline;
mod review;
mod scope;
mod wire;

#[cfg(test)]
mod tests;

pub use review::{Finding, NAMED_KINDS, Provenance, review};
pub use scope::{Change, DeclarationKind, ScopeCode, ScopeFinding, ScopeMode, WorkScope};

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::base::json::Json;
use crate::compile::Program;
use crate::diag::{Diagnostic, sort_and_dedup};
use crate::editor::{self, Command, Editor, IdentityMap, Page, Ran};
use crate::eval::package_map::{Written, package_value, with_package_from, written_value};
use crate::syntax::document::Content;
use crate::syntax::folder::Folder;
use crate::syntax::{self, lines::print_package};
use crate::value::Value;

use review::Trace;
use wire::{Error, Result, object, text};

/// Authoring protocol version; independent of language and shell wire versions.
pub const API_VERSION: u32 = 1;

/// Maximum encoded request bytes, before JSON parsing. This protocol budget is
/// the maximum UTF-8 byte length of one engine text; package limits still apply.
pub const MAX_REQUEST_BYTES: usize = crate::eval::limits::TEXT_CODE_POINTS * 4;

/// Reads bounded UTF-8 JSON without rounding a transport ID into a valid one.
/// Adapters parsing untrusted text use this before handing the request to
/// `Session::handle`, which validates its schema and executes it.
pub fn parse_request(input: &[u8]) -> std::result::Result<Json, String> {
    read_request(input).map_err(|error| error.message)
}

fn read_request(input: &[u8]) -> wire::Result<Json> {
    if input.len() > MAX_REQUEST_BYTES {
        Err(wire::Error::new("request-too-large", "The authoring request exceeds its byte budget."))
    } else {
        wire::read_request(input)
    }
}

/// One accepted editor transaction and the exact context passed to the general
/// command function. This is a replay record, not saved designer history.
#[derive(Debug, Clone)]
pub struct CommandTransaction {
    pub commands: Value,
    pub page: Option<String>,
    pub selection: Option<String>,
    pub atomic: bool,
}

impl CommandTransaction {
    /// The same command transport accepted by this API. Values and type nodes
    /// keep their canonical source tags so symbols cannot become plain text.
    pub fn to_json(&self) -> std::result::Result<Json, String> {
        let commands = wire::commands_json(&self.commands).map_err(|error| error.message)?;
        Ok(object(vec![
            ("commands", commands),
            ("page", self.page.as_deref().map_or(Json::Null, text)),
            ("selection", self.selection.as_deref().map_or(Json::Null, text)),
            ("atomic", Json::Bool(self.atomic)),
        ]))
    }
}

/// The methods this protocol implements. `capabilities` lists those its
/// session offers ([`Methods`]): all of them unless the host offers fewer.
pub const METHODS: &[&str] = &[
    "capabilities",
    "open",
    "inspect",
    "check",
    "review",
    "changes",
    "change-set",
    "format",
    "outline",
    "subtree",
    "options",
    "complete",
    "value-controls",
    "tokens-import",
    "tokens-export",
    "builder-start",
    "builder-answer",
    "builder-finish",
    "builder-references",
    "builder-use-reference",
    "builder-reference-operation",
    "builder-reference-back",
    "builder-reference-cancel",
    "preview",
    "apply",
];

/// The methods of [`METHODS`] a session offers, in that order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Methods(Vec<&'static str>);

impl Methods {
    /// Every method of the protocol.
    pub fn all() -> Methods {
        Methods(METHODS.to_vec())
    }

    /// Every method but `excluded`: each a distinct method of the protocol
    /// other than `capabilities`, which tells a client what is offered.
    pub fn excluding(excluded: &[&str]) -> std::result::Result<Methods, String> {
        for (index, name) in excluded.iter().enumerate() {
            if !METHODS.contains(name) {
                return Err(format!("`{name}` is not a method of the authoring protocol."));
            }
            if *name == "capabilities" {
                return Err(
                    "`capabilities` is always offered: it tells a client what is offered.".to_string()
                );
            }
            if excluded[..index].contains(name) {
                return Err(format!("`{name}` is excluded more than once."));
            }
        }
        Ok(Methods(METHODS.iter().copied().filter(|method| !excluded.contains(method)).collect()))
    }

    /// The offered methods, in the protocol's order.
    pub fn names(&self) -> &[&'static str] {
        &self.0
    }

    /// Whether `method` is offered.
    pub fn offers(&self, method: &str) -> bool {
        self.0.contains(&method)
    }
}

impl Default for Methods {
    fn default() -> Methods {
        Methods::all()
    }
}

/// A change set as a host writes it ([`Session::change_set_files`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ChangeSetFiles {
    /// The record `change-set` answers.
    pub record: Json,
    /// Every file of the record's end document by path: a text file's
    /// UTF-8 bytes, another file's own; what its `after` stamps hash.
    pub files: BTreeMap<String, Vec<u8>>,
    /// The accepted transactions after its last checkpoint, which it does
    /// not hold.
    pub pending: usize,
}

#[derive(Clone)]
struct Document {
    value: Value,
    context: crate::check::Context,
    page: Option<String>,
    selection: Option<String>,
    /// The package reader ignores these; snapshots still preserve their bytes.
    hidden: BTreeMap<String, Content>,
    transaction: Option<CommandTransaction>,
    /// How the transaction that made this candidate moved identities.
    moves: IdentityMap,
    /// What the run that made this candidate read of each command of its
    /// transaction: what the review follows its records by once it is
    /// accepted.
    trace: Trace,
}

struct Proposal {
    token: String,
    revision: u64,
    document: Document,
}

/// The bytes the change journal holds after its base: one request's byte
/// budget.
const JOURNAL_BYTES: usize = MAX_REQUEST_BYTES;

/// One owner of an accepted document. A host must route human and model edits
/// through the same owner for revision comparison to protect the live document.
/// A standalone CLI session cannot protect a separate running App session.
#[derive(Default)]
pub struct Session {
    document: Option<Document>,
    revision: u64,
    proposal_sequence: u64,
    builder_sequence: u64,
    builder: Option<builder::State>,
    /// Only the latest preview is retained, bounding retained candidate memory.
    proposal: Option<Proposal>,
    applied: Option<CommandTransaction>,
    /// The document as `open` read it and how accepted edits moved its
    /// identities since, the base of `review` and of the work scope's
    /// ownership and roots; shared with the scope rule of an `options`
    /// editor. No acknowledgement changes it.
    provenance: Option<Rc<Provenance>>,
    /// The accepted transactions since `open`, closed into checkpoints,
    /// after the last one a host acknowledged.
    changes: Option<changes::Changes>,
    /// The host's work scope; a session opened with one opens no other.
    scope: Option<WorkScope>,
    /// The methods the host offers; every method unless it offers fewer.
    methods: Methods,
}

/// A fully validated merge held until the host's durable folder save finishes.
/// The exclusive session borrow prevents an edit between preparation and
/// acceptance. Dropping it after any disk failure changes no session state.
pub struct ReconciledSave<'a> {
    session: &'a mut Session,
    state: ReconciledState,
}

struct ReconciledState {
    document: Document,
    changes: changes::Changes,
    revision: u64,
    changed: bool,
    provenance: Option<Rc<Provenance>>,
    scope: Option<WorkScope>,
}

impl ReconciledSave<'_> {
    /// Call only after the host has durably written and verified the exact
    /// prepared files. Every fallible operation already ran in preparation.
    pub fn accept(self) {
        let state = self.state;
        self.session.document = Some(state.document);
        self.session.changes = Some(state.changes);
        self.session.revision = state.revision;
        self.session.provenance = state.provenance;
        self.session.scope = state.scope;
        if state.changed {
            self.session.proposal = None;
            self.session.builder = None;
            self.session.applied = None;
        }
    }
}

impl Session {
    /// Prepare adoption of the host's reviewed three-way merge. The host
    /// remains responsible for disk snapshot guards and durable atomic I/O.
    /// The same WorkScope grants and surviving agent-owned origins remain;
    /// human-adopted sources form a fresh policy/provenance epoch. A disk
    /// merge grants no authority over another live owner or saved App project.
    pub fn prepare_reconciled_save<'a>(
        &'a mut self,
        expected_revision: &str,
        sequence: usize,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> std::result::Result<ReconciledSave<'a>, Json> {
        let prepare = || -> Result<ReconciledState> {
            let current = self.current()?;
            if self.revision.to_string() != expected_revision {
                return Err(Error::new("stale-revision", "The document changed after the merge preview."));
            }
            let journal = self.change_journal()?;
            if journal.pending() != 0 {
                return Err(Error::new("pending-merge", "Finish pending transactions before merging."));
            }
            if journal.change_set()?.get("sequence") != Some(&Json::Number(sequence as f64)) {
                return Err(Error::new("stale-sequence", "The checkpoint changed after the merge preview."));
            }
            let folder = read_package(
                files
                    .iter()
                    .map(|(path, bytes)| (path.clone(), Content::from_bytes(path, bytes.clone())))
                    .collect(),
            )
            .map_err(|d| Error::diagnostics("parse-failed", "The resolved merge does not parse.", d))?;
            let context = crate::check::Context::from_folder(&folder);
            let (diagnostics, _) = crate::check::checked_with(&folder.package, &context);
            let unsupported = Program::unimplemented(&folder.package);
            if !runnable(&diagnostics, &unsupported) {
                return Err(Error::diagnostics(
                    "not-runnable",
                    "The resolved merge is not runnable.",
                    diagnostics.to_vec(),
                ));
            }
            let mut editor = Editor::with_context(&folder.package, context.clone());
            if let Some(page) = current.page.as_deref().and_then(Page::from_file)
                && let Ok(opened) = editor.apply(&Command::Open(page))
            {
                editor = opened;
            }
            if let Some(selected) = current.selection.as_deref()
                && let Ok(selected) = editor.apply(&Command::SelectNode(selected.to_string()))
            {
                editor = selected;
            }
            let mut document = Document {
                value: package_value(&folder),
                context,
                page: editor.page().map(Page::file),
                selection: editor.selection_identity(),
                hidden: current.hidden.clone(),
                transaction: None,
                moves: IdentityMap::default(),
                trace: Trace::default(),
            };
            document.snapshot()?;
            let written = written_value(&document.value).map_err(Error::unfit)?;
            let current_written = written_value(&current.value).map_err(Error::unfit)?;
            let (before, _) = current.print(&current_written)?;
            let (after, after_lines) = document.print(&written)?;
            let unchanged = before.len() == after.len()
                && before
                    .iter()
                    .all(|(path, bytes)| after.get(path).is_some_and(|next| next.bytes() == bytes.bytes()))
                && current.page == document.page
                && current.selection == document.selection;
            let revision = if unchanged {
                document = current.clone();
                self.revision
            } else {
                self.revision.checked_add(1).ok_or_else(|| {
                    Error::new("revision-exhausted", "This session cannot accept another revision.")
                })?
            };
            let written = written_value(&document.value).map_err(Error::unfit)?;
            let changes = changes::Changes::saved(&document, &written, sequence)?;
            let changed = revision != self.revision;
            let (provenance, scope) = if changed {
                let scope = match (&self.scope, &self.provenance) {
                    (Some(scope), Some(provenance)) => {
                        Some(scope::reconciled_scope(scope, provenance, &after_lines, files))
                    }
                    _ => self.scope.clone(),
                };
                let provenance = self.provenance.as_ref().map(|previous| {
                    Rc::new(previous.reconciled(
                        &current_written.package,
                        written.package.clone(),
                        document.context.clone(),
                    ))
                });
                (provenance, scope)
            } else {
                (self.provenance.clone(), self.scope.clone())
            };
            Ok(ReconciledState { document, changes, revision, changed, provenance, scope })
        };
        let state = prepare().map_err(Error::json)?;
        Ok(ReconciledSave { session: self, state })
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// The current document value, shared with the general document functions.
    pub fn document(&self) -> Option<&Value> {
        self.document.as_ref().map(|document| &document.value)
    }

    /// Opaque within this session. Clients copy it; they do not increment it.
    pub fn revision(&self) -> Option<String> {
        self.document.as_ref().map(|_| self.revision.to_string())
    }

    /// Where the accepted document's nodes came from since the last `open`.
    pub fn provenance(&self) -> Option<&Provenance> {
        self.provenance.as_deref()
    }

    /// The work scope `open` gave this session.
    pub fn scope(&self) -> Option<&WorkScope> {
        self.scope.as_ref()
    }

    /// Offers only `methods` from now on: `capabilities` lists them, and a
    /// request for another method of the protocol is refused with
    /// `method-not-offered` before it runs, changing nothing. No request
    /// changes what is offered.
    pub fn offer(&mut self, methods: Methods) {
        self.methods = methods;
    }

    /// The change set with every file of its end document, as a host
    /// writes it. It refuses as `change-set` does, with the `error`
    /// object of that response.
    pub fn change_set_files(&self) -> std::result::Result<ChangeSetFiles, Json> {
        let read = || -> Result<ChangeSetFiles> {
            let journal = self.change_journal()?;
            let record = journal.change_set()?;
            Ok(ChangeSetFiles { record, files: journal.end_files()?, pending: journal.pending() })
        };
        read().map_err(Error::json)
    }

    /// Tells the session that the change set up to the checkpoint
    /// `sequence` is durably stored: a host's act, like [`Session::offer`],
    /// and no method of the protocol. The checkpoints up to it leave the
    /// change journal, and its end becomes the base that later checkpoints
    /// and the change set compose from; sequences keep counting. The
    /// accepted document, the pending transactions, the work scope and the
    /// [`Provenance`] stay as they are. A host calls it only once what it
    /// stored is the change set's end. A sequence the session has no
    /// checkpoint of (`unknown-checkpoint`), or one already acknowledged
    /// (`acknowledged-checkpoint`), is refused without a change, with the
    /// `error` object of a response.
    pub fn acknowledge(&mut self, sequence: usize) -> std::result::Result<(), Json> {
        let journal = self
            .changes
            .as_mut()
            .ok_or_else(|| Error::new("no-document", "Open a document first.").json())?;
        journal.acknowledge(sequence).map_err(Error::json)
    }

    /// Takes the latest successfully applied transaction. Failed requests and
    /// previews do not replace it; open resets it. Retention is bounded to one.
    pub fn take_applied_transaction(&mut self) -> Option<CommandTransaction> {
        self.applied.take()
    }

    /// Handles UTF-8 JSON with the same byte budget as a streaming transport.
    /// Invalid, oversized and non-UTF-8 input never changes session state.
    pub fn handle_bytes(&mut self, input: &[u8]) -> String {
        match read_request(input) {
            Ok(request) => self.handle(&request).to_text(),
            Err(error) => self.response(Json::Null, Err(error)).to_text(),
        }
    }

    /// Handles exactly one JSON request, returning a single-line JSON response.
    pub fn handle_json(&mut self, input: &str) -> String {
        self.handle_bytes(input.as_bytes())
    }

    /// Handles an already parsed request. It is validated before execution.
    /// A caller parsing untrusted bytes must also preserve and validate the
    /// numeric ID's source spelling; `handle_bytes` checks it before execution.
    pub fn handle(&mut self, request: &Json) -> Json {
        let id = match wire::request_id(request) {
            Ok(id) => id,
            Err(error) => return self.response(Json::Null, Err(error)),
        };
        let result = wire::validate_request(request)
            .and_then(|()| self.offered(request))
            .and_then(|()| self.execute(request));
        self.response(id, result)
    }

    /// Refuses a method of the protocol the host does not offer.
    fn offered(&self, request: &Json) -> Result<()> {
        let method = wire::required_text(request, "method")?;
        if self.methods.offers(method) {
            return Ok(());
        }
        Err(Error::new("method-not-offered", format!("This host does not offer the method `{method}`.")))
    }

    fn response(&self, id: Json, result: Result<Json>) -> Json {
        let mut fields = vec![
            ("api", Json::Number(f64::from(API_VERSION))),
            ("id", id),
            ("revision", self.revision().as_deref().map_or(Json::Null, text)),
        ];
        match result {
            Ok(result) => fields.extend([("ok", Json::Bool(true)), ("result", result)]),
            Err(error) => fields.extend([("ok", Json::Bool(false)), ("error", error.json())]),
        }
        object(fields)
    }

    fn execute(&mut self, request: &Json) -> Result<Json> {
        match wire::required_text(request, "method")? {
            "capabilities" => Ok(self.capabilities()),
            "open" => self.open(request),
            "inspect" | "format" => self.snapshot(),
            "check" => self.check(),
            "review" => self.review(),
            "changes" => self.change_journal()?.since(changes::after(request)?),
            "change-set" => self.change_journal()?.change_set(),
            "outline" => {
                let written = written_value(&self.current()?.value).map_err(Error::unfit)?;
                Ok(outline::outline(&written))
            }
            "subtree" => {
                let written = written_value(&self.current()?.value).map_err(Error::unfit)?;
                outline::subtree(&written.package, wire::required_text(request, "target")?)
            }
            "options" => {
                let editor = self.scoped(self.current()?.editor()?);
                options::options(&editor, wire::required(request, "query")?)
            }
            "complete" => self.complete(request),
            "tokens-import" => self.tokens_import(request),
            "tokens-export" => self.tokens_export(request),
            "builder-start" => self.builder_start(request),
            "builder-answer" => self.builder_answer(request),
            "builder-finish" => self.builder_finish(request),
            "builder-references" => self.builder_references(request),
            "builder-use-reference" => self.builder_use_reference(request),
            "builder-reference-operation" => self.builder_reference_operation(request),
            "builder-reference-back" => self.builder_reference_back(request),
            "builder-reference-cancel" => self.builder_reference_cancel(request),
            "value-controls" => {
                let document = self.current()?;
                let target = wire::required_text(request, "target")?;
                let controls = editor::value_controls(&document.value, target).map_err(Error::eval)?;
                Ok(object(vec![
                    ("validity", text("type-candidates")),
                    ("controls", wire::value_json(&controls)?),
                ]))
            }
            "apply" | "preview" => self.edit(request),
            _ => Err(Error::new("unsupported-method", "This authoring method is not implemented.")),
        }
    }

    fn capabilities(&self) -> Json {
        let (major, minor, patch) = crate::engine::load::ENGINE_VERSION;
        object(vec![
            ("api_version", Json::Number(f64::from(API_VERSION))),
            ("language", Json::Number(f64::from(syntax::LANGUAGE))),
            ("engine", text(&format!("{major}.{minor}.{patch}"))),
            ("max_request_bytes", Json::Number(MAX_REQUEST_BYTES as f64)),
            ("methods", Json::Array(self.methods.names().iter().map(|method| text(method)).collect())),
            (
                "command_kinds",
                Json::Array(editor::CommandKind::ALL.iter().map(|kind| text(kind.label())).collect()),
            ),
            ("value_input", text("json-or-desen-source")),
            ("value_builder", text("typed-partial")),
            (
                "native_value_builder",
                object(vec![
                    ("function", text("value-builder")),
                    ("state_owner", text("immutable-document")),
                    (
                        "operations",
                        Json::Array(
                            editor::value_builder_operations().iter().map(|name| text(name)).collect(),
                        ),
                    ),
                    ("finish", text("ordinary-command")),
                ]),
            ),
            ("runtime_support", text("check-current-document")),
            ("work_scope", scope::capabilities()),
        ])
    }

    /// `editor`, keeping its options to the session's work scope by the
    /// function that judges every candidate.
    fn scoped(&self, editor: Editor) -> Editor {
        match (&self.scope, &self.provenance) {
            (Some(scope), Some(provenance)) => editor.admitting(scope::admission(scope, provenance)),
            _ => editor,
        }
    }

    fn current(&self) -> Result<&Document> {
        self.document.as_ref().ok_or_else(|| Error::new("no-document", "Open a document first."))
    }

    /// The change journal of the opened document.
    fn change_journal(&self) -> Result<&changes::Changes> {
        self.changes.as_ref().ok_or_else(|| Error::new("no-document", "Open a document first."))
    }

    fn guard(&self, request: &Json) -> Result<()> {
        self.current()?;
        let expected = wire::required_text(request, "expected_revision")?;
        if expected != self.revision.to_string() {
            return Err(Error::new(
                "stale-revision",
                "The document changed; read it and renew the proposal.",
            ));
        }
        Ok(())
    }

    fn open(&mut self, request: &Json) -> Result<Json> {
        if self.scope.is_some() {
            return Err(Error::new(
                "scope-locked",
                "This session was opened with a work scope; other work needs a new session.",
            ));
        }
        if self.document.is_some() {
            self.guard(request)?;
        } else if request.get("expected_revision").is_some() {
            return Err(Error::new("no-document", "A new session has no document revision."));
        }
        let scope = match request.get("scope") {
            None | Some(Json::Null) => None,
            Some(scope) => Some(scope::read(scope)?),
        };
        let files = wire::read_files(wire::required(request, "files")?)?;
        let hidden = files
            .iter()
            .filter(|(path, _)| path.split('/').any(|part| part.starts_with('.')))
            .cloned()
            .collect();
        let mut folder = read_package(files).map_err(|diagnostics| {
            Error::diagnostics(
                "parse-failed",
                "The package could not be opened without losing unparsed files.",
                diagnostics,
            )
        })?;
        let context = crate::check::Context::from_folder(&folder);
        crate::editor::requirements::refresh_package(&mut folder.package, &context);
        let editor = Editor::with_context(&folder.package, context.clone());
        let document = Document {
            value: package_value(&folder),
            context,
            page: editor.page().map(Page::file),
            selection: None,
            hidden,
            transaction: None,
            moves: IdentityMap::default(),
            trace: Trace::default(),
        };
        // Build the complete response before replacing the accepted document.
        let snapshot = document.snapshot()?;
        if let Some(root) =
            scope.as_ref().and_then(|scope| scope::missing_root(scope, &snapshot, &document.hidden))
        {
            return Err(Error::new(
                "unknown-scope-target",
                format!("The scope root `{root}` names no node of the opened document."),
            ));
        }
        let snapshot = with_scope(snapshot, scope.as_ref());
        let written = written_value(&document.value).map_err(Error::unfit)?;
        let changes = changes::Changes::open(&document, &written)?;
        self.advance()?;
        self.provenance =
            Some(Rc::new(Provenance::new(written.package).with_context(document.context.clone())));
        self.changes = Some(changes);
        self.document = Some(document);
        self.scope = scope;
        Ok(snapshot)
    }

    fn snapshot(&self) -> Result<Json> {
        self.view(self.current()?)
    }

    /// The snapshot of `document` in this session: with its work scope.
    fn view(&self, document: &Document) -> Result<Json> {
        Ok(with_scope(document.snapshot()?, self.scope.as_ref()))
    }

    /// Refuses a candidate with a change the work scope does not allow. A
    /// candidate that reads like the accepted document is still judged when
    /// its transaction moved or deleted nodes.
    fn within_scope(&self, candidate: &Document) -> Result<()> {
        let (Some(scope), Some(provenance)) = (&self.scope, &self.provenance) else { return Ok(()) };
        let current = self.current()?;
        if candidate.value.same(&current.value) && candidate.moves.is_empty() {
            return Ok(());
        }
        let accepted = written_value(&current.value).map_err(Error::unfit)?;
        let next = written_value(&candidate.value).map_err(Error::unfit)?;
        let mut findings =
            scope::scope_allows(provenance, &accepted.package, &next.package, &candidate.moves, scope);
        findings.extend(scope::asset_files_allows(&accepted.files, &next.files, scope));
        if findings.is_empty() { Ok(()) } else { Err(scope::refusal(&findings)) }
    }

    fn check(&self) -> Result<Json> {
        let written = written_value(&self.current()?.value).map_err(Error::unfit)?;
        let (diagnostics, _) = crate::check::checked_with(&written.package, &self.current()?.context);
        let mut diagnostics = diagnostics.to_vec();
        let unsupported = Program::unimplemented(&written.package);
        sort_and_dedup(&mut diagnostics);
        Ok(object(vec![
            ("valid", Json::Bool(!diagnostics.iter().any(Diagnostic::is_error))),
            ("runnable", Json::Bool(runnable(&diagnostics, &unsupported))),
            ("diagnostics", wire::diagnostics_json(&diagnostics)),
            ("unsupported", wire::diagnostics_json(&unsupported)),
        ]))
    }

    /// The structural review of the change accepted since `open`. It reads
    /// the unnamed records of the pending transactions still open: no
    /// command of a closed checkpoint has a finding (`changes.rs`).
    fn review(&self) -> Result<Json> {
        let current = self.current()?;
        let provenance =
            self.provenance.as_deref().ok_or_else(|| Error::new("no-document", "Open a document first."))?;
        let records = self.change_journal()?.unnamed_records();
        let after = written_value(&current.value).map_err(Error::unfit)?;
        let findings = review(provenance, &after.package, &records, self.scope.as_ref());
        Ok(review_json(&findings))
    }

    fn advance(&mut self) -> Result<()> {
        self.revision = self.revision.checked_add(1).ok_or_else(|| {
            Error::new("revision-exhausted", "This session cannot accept another revision.")
        })?;
        self.proposal = None;
        self.builder = None;
        self.applied = None;
        Ok(())
    }

    fn complete(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let current = self.current()?;
        let input = wire::required_text(request, "input")?;
        let source = wire::required_text(request, "text")?;
        crate::eval::limits::check_text(source).map_err(Error::eval)?;
        let editor = current.editor()?;
        let command = options::complete(&editor, wire::required(request, "query")?, input, source)?;
        let (next, moves) = editor.apply_traced(&command).map_err(Error::rejection)?;
        let Value::Record(original) = &current.value else {
            return Err(Error::new("internal-error", "The accepted document is not a record."));
        };
        let written = written_value(&current.value).map_err(Error::unfit)?;
        let record = editor::command_value(&command);
        let mut trace = Trace::default();
        let ran = Ran {
            before: editor.document(),
            after: next.document(),
            moves: &moves,
            page_before: editor.page(),
            page: next.page(),
            selection: next.selection(),
        };
        trace.record(&record, &ran);
        let candidate = Document {
            value: with_package_from(original, Some(&written.package), next.document()),
            context: current.context.clone(),
            page: next.page().map(Page::file),
            selection: next.selection_identity(),
            hidden: current.hidden.clone(),
            transaction: Some(CommandTransaction {
                commands: Value::list(vec![record]),
                page: current.page.clone(),
                selection: current.selection.clone(),
                atomic: false,
            }),
            moves,
            trace,
        };
        self.preview_candidate(candidate)
    }

    /// `tokens-import`: the DTCG files in `files`, read against the accepted
    /// document into general editor commands (`tokens::import`), run as one
    /// atomic `run-commands` and previewed like a completion: the work
    /// scope and the token policy judge the candidate, and `apply` with the
    /// proposal accepts it. The journal holds the commands, not the DTCG
    /// text.
    fn tokens_import(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let current = self.current()?;
        let files = wire::read_texts(wire::required(request, "files")?)?;
        let source =
            match (wire::optional_text(request, "tokens")?, wire::optional_text(request, "resolver")?) {
                (Some(path), None) => crate::tokens::Source::Tokens(path),
                (None, Some(path)) => crate::tokens::Source::Resolver(path),
                _ => {
                    return Err(Error::new(
                        "invalid-request",
                        "Give exactly one of `tokens` and `resolver`.",
                    ));
                }
            };
        let written = written_value(&current.value).map_err(Error::unfit)?;
        let families = crate::tokens::families(written.files.iter().map(|(path, _)| path.as_str()));
        let imported =
            crate::tokens::import(&written.package, &families, &files, source).map_err(|diagnostics| {
                Error::diagnostics("tokens-invalid", "The token files cannot be imported.", diagnostics)
            })?;
        let page = current.page.as_deref().map(Value::text);
        let selection = current.selection.as_deref().map(Value::text);
        let candidate = current.run_commands(&imported.commands, true, selection.as_ref(), page.as_ref())?;
        let commands = wire::commands_json(&imported.commands)?;
        let collections = imported
            .summary
            .iter()
            .map(|s| {
                object(vec![
                    ("name", text(&s.name)),
                    ("created", Json::Bool(s.created)),
                    ("added", Json::Number(s.added as f64)),
                    ("changed", Json::Number(s.changed as f64)),
                ])
            })
            .collect();
        let preview = self.preview_candidate(candidate)?;
        let Json::Object(mut fields) = preview else {
            return Err(Error::new("internal-error", "A preview is an object."));
        };
        fields.push(("commands".to_string(), commands));
        fields.push(("collections".to_string(), Json::Array(collections)));
        fields.push(("diagnostics".to_string(), wire::diagnostics_json(&imported.diagnostics)));
        Ok(Json::Object(fields))
    }

    /// `tokens-export`: read-only; the revision does not change.
    fn tokens_export(&self, request: &Json) -> Result<Json> {
        let written = written_value(&self.current()?.value).map_err(Error::unfit)?;
        let names = match request.get("collections") {
            None | Some(Json::Null) => None,
            Some(Json::Array(items)) => Some(
                items
                    .iter()
                    .map(|item| match item {
                        Json::String(name) => Ok(name.clone()),
                        _ => Err(Error::new("invalid-request", "`collections` lists collection names.")),
                    })
                    .collect::<Result<Vec<_>>>()?,
            ),
            Some(_) => return Err(Error::new("invalid-request", "`collections` lists collection names.")),
        };
        if let Some(missing) =
            names.iter().flatten().find(|name| !written.package.variables.contains_key(name.as_str()))
        {
            return Err(Error::new("unknown-collection", format!("There is no collection `{missing}`.")));
        }
        let exported = crate::tokens::export(&written.package, names.as_deref()).map_err(|diagnostics| {
            Error::diagnostics("tokens-unrepresentable", "These collections have no DTCG form.", diagnostics)
        })?;
        Ok(object(vec![
            ("tokens", text(&exported.tokens)),
            ("resolver", exported.resolver.as_deref().map_or(Json::Null, text)),
            ("collections", Json::Array(exported.collections.iter().map(|name| text(name)).collect())),
            ("diagnostics", wire::diagnostics_json(&exported.diagnostics)),
        ]))
    }

    fn preview_candidate(&mut self, document: Document) -> Result<Json> {
        self.within_scope(&document)?;
        let snapshot = self.view(&document)?;
        let sequence = self.proposal_sequence.checked_add(1).ok_or_else(|| {
            Error::new("revision-exhausted", "This session cannot preview another proposal.")
        })?;
        let token = format!("p{sequence}");
        self.proposal_sequence = sequence;
        self.proposal = Some(Proposal { token: token.clone(), revision: self.revision, document });
        Ok(object(vec![("proposal", text(&token)), ("snapshot", snapshot)]))
    }

    fn edit(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let preview = wire::required_text(request, "method")? == "preview";
        if let Some(token) = wire::optional_text(request, "proposal")? {
            if preview
                || request.get("commands").is_some()
                || request.get("atomic").is_some()
                || request.get("page").is_some()
                || request.get("selection").is_some()
            {
                return Err(Error::new("invalid-request", "Apply a preview token without command fields."));
            }
            let proposal = self.proposal.as_ref().filter(|p| p.token == token).ok_or_else(|| {
                Error::new("unknown-proposal", "The proposal is not this session's latest preview.")
            })?;
            if proposal.revision != self.revision {
                return Err(Error::new("stale-revision", "The preview was made from an older document."));
            }
            let candidate = proposal.document.clone();
            return self.accept(candidate);
        }
        let candidate = self.candidate(request)?;
        if preview { self.preview_candidate(candidate) } else { self.accept(candidate) }
    }

    /// Accepts a candidate from any path: a direct `apply`, or the token of
    /// a preview, a completion or a finished builder. Its moves follow the
    /// session's provenance, and its transaction joins the change journal.
    /// What the journal does with it is worked out first: a transaction it
    /// could not hold is refused, and nothing is accepted.
    fn accept(&mut self, mut candidate: Document) -> Result<Json> {
        self.within_scope(&candidate)?;
        let snapshot = self.view(&candidate)?;
        let transaction = candidate.transaction.take();
        let moves = std::mem::take(&mut candidate.moves);
        let trace = std::mem::take(&mut candidate.trace);
        let current = self.current()?;
        let provenance = self.provenance.as_deref().map(|provenance| provenance.followed(&moves));
        let step = match (&self.changes, &transaction, &provenance) {
            (Some(changes), Some(transaction), Some(provenance)) => Some(changes.step(
                changes::composed(&current.value, transaction),
                &moves,
                &trace,
                &candidate,
                provenance,
                self.scope.as_ref(),
            )?),
            _ => None,
        };
        if !candidate.value.same(&current.value)
            || candidate.page != current.page
            || candidate.selection != current.selection
        {
            self.advance()?;
            self.document = Some(candidate);
        } else {
            self.proposal = None;
        }
        if let Some(provenance) = provenance {
            self.provenance = Some(Rc::new(provenance));
        }
        if let (Some(changes), Some(step)) = (&mut self.changes, step) {
            changes.keep(step);
        }
        self.applied = transaction;
        Ok(snapshot)
    }

    fn candidate(&self, request: &Json) -> Result<Document> {
        let current = self.current()?;
        let commands = wire::read_commands(wire::required(request, "commands")?)?;
        let atomic = wire::optional_bool(request, "atomic")?.unwrap_or(true);
        let page = wire::optional_context(request, "page", current.page.as_deref())?;
        let selection = wire::optional_context(request, "selection", current.selection.as_deref())?;
        current.run_commands(&commands, atomic, selection.as_ref(), page.as_ref())
    }
}

/// The package `open` reads from `files`, as every reader reads a package
/// folder (02 §1-§2): refused, with the reader's diagnostics, unless every
/// file is read into the document, each within its size limit (02 §2 item
/// 6), and the manifest is among them. A checkpoint's end files are read by
/// it too, so that every checkpoint opens again (`changes.rs`).
fn read_package(files: Vec<(String, Content)>) -> std::result::Result<Folder, Vec<Diagnostic>> {
    let folder = syntax::read_folder(files, &[]);
    if folder.has_manifest && folder.diagnostics.is_empty() { Ok(folder) } else { Err(folder.diagnostics) }
}

/// Whether a package with these check `diagnostics` and `unsupported` uses
/// is runnable, as `check` answers: valid, and with no use of a construct
/// this engine build does not run. A checkpoint closes only on one.
fn runnable(diagnostics: &[Diagnostic], unsupported: &[Diagnostic]) -> bool {
    !diagnostics.iter().any(Diagnostic::is_error) && unsupported.is_empty()
}

/// `[{code,identity,related,message,blocking}]`, the findings of `review`.
fn findings_json(findings: &[Finding]) -> Json {
    let finding = |finding: &Finding| {
        object(vec![
            ("code", text(finding.code)),
            ("identity", finding.identity.as_deref().map_or(Json::Null, text)),
            ("related", Json::Array(finding.related.iter().map(|identity| text(identity)).collect())),
            ("message", text(&finding.message)),
            ("blocking", Json::Bool(finding.blocking)),
        ])
    };
    Json::Array(findings.iter().map(finding).collect())
}

/// `{findings,blocking}`, the answer of `review`.
fn review_json(findings: &[Finding]) -> Json {
    object(vec![
        ("findings", findings_json(findings)),
        ("blocking", Json::Bool(findings.iter().any(|finding| finding.blocking))),
    ])
}

/// A document's files by path, and the line map of its sources.
type Printout = (BTreeMap<String, Content>, Vec<(String, String)>);

/// A session's snapshot with its work scope; `null` when it has none.
fn with_scope(snapshot: Json, scope: Option<&WorkScope>) -> Json {
    match snapshot {
        Json::Object(mut fields) => {
            fields.push(("scope".to_string(), scope.map_or(Json::Null, scope::json)));
            Json::Object(fields)
        }
        snapshot => snapshot,
    }
}

impl Document {
    /// The candidate `commands` make from this document, run as one atomic
    /// `run-commands` or, when not `atomic`, as one `run-command`, with the
    /// trace of that very run: the acceptance its review follows.
    fn run_commands(
        &self,
        commands: &Value,
        atomic: bool,
        selection: Option<&Value>,
        page: Option<&Value>,
    ) -> Result<Document> {
        let items: &[Value] = match commands {
            Value::List(items) => items,
            _ => &[],
        };
        let mut trace = Trace::default();
        let mut candidate = self.run_observed(commands, atomic, selection, page, &mut |index, ran| {
            if let Some(command) = items.get(index) {
                trace.record(command, &ran);
            }
        })?;
        candidate.trace = trace;
        Ok(candidate)
    }

    /// The document a journal's replay of `commands` gives, run as one
    /// atomic `run-commands`; it keeps no trace.
    fn replayed(
        &self,
        commands: &Value,
        selection: Option<&Value>,
        page: Option<&Value>,
    ) -> Result<Document> {
        self.run_observed(commands, true, selection, page, &mut |_, _| {})
    }

    /// [`Document::run_commands`], showing each command of the run to
    /// `observe`.
    fn run_observed(
        &self,
        commands: &Value,
        atomic: bool,
        selection: Option<&Value>,
        page: Option<&Value>,
        observe: &mut dyn FnMut(usize, Ran<'_>),
    ) -> Result<Document> {
        let (outcome, _, moves) = if atomic {
            editor::run_commands_traced(&self.value, commands, selection, page, observe)
        } else {
            let Value::List(items) = commands else {
                return Err(Error::new("invalid-request", "Commands must be a list."));
            };
            if items.len() != 1 {
                return Err(Error::new("invalid-request", "A non-atomic request needs exactly one command."));
            }
            editor::run_command_traced(&self.value, &items[0], selection, page, observe)
        }
        .map_err(Error::eval)?;
        let Value::Record(outcome) = outcome else {
            return Err(Error::new("internal-error", "The editor did not return a command outcome."));
        };
        if let Some(Value::Text(refusal)) = outcome.get("refusal") {
            let diagnostics = outcome
                .get("diagnostics")
                .map(wire::value_json)
                .transpose()?
                .unwrap_or(Json::Array(Vec::new()));
            let draft = outcome
                .get("draft")
                .filter(|value| !value.is_none())
                .map(|value| {
                    Document {
                        value: value.clone(),
                        context: {
                            let written = written_value(value).map_err(Error::unfit)?;
                            crate::check::document_context(value, &written.files)
                        },
                        page: self.page.clone(),
                        selection: self.selection.clone(),
                        hidden: self.hidden.clone(),
                        transaction: None,
                        moves: IdentityMap::default(),
                        trace: Trace::default(),
                    }
                    .snapshot()
                })
                .transpose()?;
            return Err(Error { code: "command-refused", message: refusal.to_string(), diagnostics, draft });
        }
        let optional_text = |field| match outcome.get(field) {
            Some(Value::Text(text)) => Some(text.to_string()),
            _ => None,
        };
        let value = outcome
            .get("document")
            .cloned()
            .ok_or_else(|| Error::new("internal-error", "The editor returned no document."))?;
        let written = written_value(&value).map_err(Error::unfit)?;
        let context = crate::check::document_context(&value, &written.files);
        Ok(Document {
            value,
            context,
            page: optional_text("page"),
            selection: optional_text("selection"),
            hidden: self.hidden.clone(),
            transaction: Some(CommandTransaction {
                commands: commands.clone(),
                page: page.and_then(|value| match value {
                    Value::Text(text) => Some(text.to_string()),
                    _ => None,
                }),
                selection: selection.and_then(|value| match value {
                    Value::Text(text) => Some(text.to_string()),
                    _ => None,
                }),
                atomic,
            }),
            moves,
            trace: Trace::default(),
        })
    }
    fn editor(&self) -> Result<Editor> {
        let written = written_value(&self.value).map_err(Error::unfit)?;
        let mut editor =
            Editor::with_context(&written.package, self.context.clone()).with_asset_files(&written.files);
        if let Some(page) = self.page.as_deref().and_then(Page::from_file) {
            editor = editor.apply(&Command::Open(page)).map_err(Error::rejection)?;
        }
        if let Some(selection) = self.selection.as_deref() {
            editor = editor.apply(&Command::SelectNode(selection.to_string())).map_err(Error::rejection)?;
        }
        Ok(editor)
    }

    /// The files of the document as `written` reads it, by path: its
    /// canonical sources (08 §5.1), its other files and the hidden ones;
    /// and the line map of its sources (08 §6.3).
    fn print(&self, written: &Written) -> Result<Printout> {
        let printed = print_package(&written.package)
            .ok_or_else(|| Error::new("unprintable-document", "The document has no canonical form."))?;
        let mut files: BTreeMap<String, Content> = written.files.iter().cloned().collect();
        files.extend(printed.files.into_iter().map(|(path, source)| (path, Content::Text(source.into()))));
        files.extend(self.hidden.clone());
        Ok((files, printed.lines))
    }

    fn snapshot(&self) -> Result<Json> {
        let written = written_value(&self.value).map_err(Error::unfit)?;
        let (files, lines) = self.print(&written)?;
        Ok(object(vec![
            ("files", wire::files_json(&files)?),
            (
                "lines",
                Json::Object(lines.into_iter().map(|(identity, line)| (identity, text(&line))).collect()),
            ),
            ("page", self.page.as_deref().map_or(Json::Null, text)),
            ("selection", self.selection.as_deref().map_or(Json::Null, text)),
            (
                "diagnostics",
                wire::diagnostics_json(&crate::check::checked_with(&written.package, &self.context).0),
            ),
            ("unsupported", wire::diagnostics_json(&Program::unimplemented(&written.package))),
        ]))
    }
}
