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
//! documents, which `changes` reads and `change-set` composes from the
//! opened document (`changes.rs`).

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

use crate::base::hash::WordSet;
use crate::base::json::Json;
use crate::compile::Program;
use crate::diag::{Diagnostic, sort_and_dedup};
use crate::editor::{self, Command, Editor, IdentityMap, Page, ThingRef};
use crate::eval::package_map::{Written, package_value, with_package_from, written_value};
use crate::syntax::document::Content;
use crate::syntax::{self, lines::print_package};
use crate::value::Value;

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

/// The methods this protocol implements, as `capabilities` lists them.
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
    "builder-start",
    "builder-answer",
    "builder-finish",
    "preview",
    "apply",
];

#[derive(Clone)]
struct Document {
    value: Value,
    page: Option<String>,
    selection: Option<String>,
    /// The package reader ignores these; snapshots still preserve their bytes.
    hidden: BTreeMap<String, Content>,
    transaction: Option<CommandTransaction>,
    /// How the transaction that made this candidate moved identities.
    moves: IdentityMap,
}

struct Proposal {
    token: String,
    revision: u64,
    document: Document,
}

/// The bytes the review journal and the change journal each keep: one
/// request's byte budget.
const JOURNAL_BYTES: usize = MAX_REQUEST_BYTES;

/// The commands accepted since `open`, in order, for `review`. It only
/// grows; a transaction past its budget leaves it full, keeping nothing,
/// and `review` refuses rather than judge part of the change.
#[derive(Default)]
struct Journal {
    commands: Vec<Value>,
    bytes: usize,
    full: bool,
}

impl Journal {
    fn record(&mut self, commands: &Value) {
        if self.full {
            return;
        }
        let fits = match commands {
            Value::List(items) => {
                let bytes = self.bytes.saturating_add(commands.heap_bytes(&mut WordSet::default()));
                let count = self.commands.len().saturating_add(items.len());
                (bytes <= JOURNAL_BYTES && count <= crate::eval::limits::COLLECTION_ENTRIES)
                    .then_some((bytes, items))
            }
            _ => None,
        };
        match fits {
            Some((bytes, items)) => {
                self.bytes = bytes;
                self.commands.extend(items.iter().cloned());
            }
            None => *self = Journal { commands: Vec::new(), bytes: 0, full: true },
        }
    }
}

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
    /// identities since, the base of `review`; shared with the scope rule
    /// of an `options` editor.
    provenance: Option<Rc<Provenance>>,
    journal: Journal,
    /// The accepted transactions since `open`, closed into checkpoints.
    changes: Option<changes::Changes>,
    /// The host's work scope; a session opened with one opens no other.
    scope: Option<WorkScope>,
}

impl Session {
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
        let result = wire::validate_request(request).and_then(|()| self.execute(request));
        self.response(id, result)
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
            "change-set" => {
                let journal = self.change_journal()?;
                let provenance = self
                    .provenance
                    .as_deref()
                    .ok_or_else(|| Error::new("no-document", "Open a document first."))?;
                journal.change_set(provenance.baseline())
            }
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
            "builder-start" => self.builder_start(request),
            "builder-answer" => self.builder_answer(request),
            "builder-finish" => self.builder_finish(request),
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
            ("methods", Json::Array(METHODS.iter().map(|method| text(method)).collect())),
            (
                "command_kinds",
                Json::Array(editor::CommandKind::ALL.iter().map(|kind| text(kind.label())).collect()),
            ),
            ("value_input", text("json-or-desen-source")),
            ("value_builder", text("typed-partial")),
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
        let folder = syntax::read_folder(files, &[]);
        if !folder.has_manifest || !folder.diagnostics.is_empty() {
            return Err(Error::diagnostics(
                "parse-failed",
                "The package could not be opened without losing unparsed files.",
                folder.diagnostics,
            ));
        }
        let editor = Editor::new(&folder.package);
        let document = Document {
            value: package_value(&folder),
            page: editor.page().map(Page::file),
            selection: None,
            hidden,
            transaction: None,
            moves: IdentityMap::default(),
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
        self.provenance = Some(Rc::new(Provenance::new(written.package)));
        self.journal = Journal::default();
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
        let accepted = written_value(&current.value).map_err(Error::unfit)?.package;
        let next = written_value(&candidate.value).map_err(Error::unfit)?.package;
        let findings = scope::scope_allows(provenance, &accepted, &next, &candidate.moves, scope);
        if findings.is_empty() { Ok(()) } else { Err(scope::refusal(&findings)) }
    }

    fn check(&self) -> Result<Json> {
        let written = written_value(&self.current()?.value).map_err(Error::unfit)?;
        let mut diagnostics = crate::check::check_package(&written.package);
        let unsupported = Program::unimplemented(&written.package);
        sort_and_dedup(&mut diagnostics);
        Ok(object(vec![
            ("valid", Json::Bool(!diagnostics.iter().any(Diagnostic::is_error))),
            ("runnable", Json::Bool(runnable(&diagnostics, &unsupported))),
            ("diagnostics", wire::diagnostics_json(&diagnostics)),
            ("unsupported", wire::diagnostics_json(&unsupported)),
        ]))
    }

    /// The structural review of the change accepted since `open`.
    fn review(&self) -> Result<Json> {
        let current = self.current()?;
        let provenance =
            self.provenance.as_deref().ok_or_else(|| Error::new("no-document", "Open a document first."))?;
        if self.journal.full {
            return Err(Error::new(
                "journal-overflow",
                "The commands accepted since `open` passed the review journal's byte budget; reopen the document to review the changes after it.",
            ));
        }
        let after = written_value(&current.value).map_err(Error::unfit)?;
        let findings = review(provenance, &after.package, &self.journal.commands);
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
        let candidate = Document {
            value: with_package_from(original, Some(&written.package), next.document()),
            page: next.page().map(Page::file),
            selection: next.selection().map(ThingRef::identity),
            hidden: current.hidden.clone(),
            transaction: Some(CommandTransaction {
                commands: Value::list(vec![editor::command_value(&command)]),
                page: current.page.clone(),
                selection: current.selection.clone(),
                atomic: false,
            }),
            moves,
        };
        self.preview_candidate(candidate)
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
    fn accept(&mut self, mut candidate: Document) -> Result<Json> {
        self.within_scope(&candidate)?;
        let snapshot = self.view(&candidate)?;
        let transaction = candidate.transaction.take();
        let moves = std::mem::take(&mut candidate.moves);
        let current = self.current()?;
        let journaled =
            transaction.as_ref().map(|transaction| changes::composed(&current.value, transaction));
        if !candidate.value.same(&current.value)
            || candidate.page != current.page
            || candidate.selection != current.selection
        {
            self.advance()?;
            self.document = Some(candidate);
        } else {
            self.proposal = None;
        }
        if let Some(provenance) = &mut self.provenance {
            Rc::make_mut(provenance).follow(&moves);
        }
        if let Some(transaction) = &transaction {
            self.journal.record(&transaction.commands);
        }
        if let (Some(changes), Some(commands)) = (&mut self.changes, journaled) {
            changes.record(commands, &moves);
        }
        if let (Some(changes), Some(document), Some(provenance)) =
            (&mut self.changes, &self.document, &self.provenance)
        {
            changes.settle(document, provenance, &self.journal);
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
    fn run_commands(
        &self,
        commands: &Value,
        atomic: bool,
        selection: Option<&Value>,
        page: Option<&Value>,
    ) -> Result<Document> {
        let (outcome, _, moves) = if atomic {
            editor::run_commands_traced(&self.value, commands, selection, page)
        } else {
            let Value::List(items) = commands else {
                return Err(Error::new("invalid-request", "Commands must be a list."));
            };
            if items.len() != 1 {
                return Err(Error::new("invalid-request", "A non-atomic request needs exactly one command."));
            }
            editor::run_command_traced(&self.value, &items[0], selection, page)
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
                        page: self.page.clone(),
                        selection: self.selection.clone(),
                        hidden: self.hidden.clone(),
                        transaction: None,
                        moves: IdentityMap::default(),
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
        Ok(Document {
            value,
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
        })
    }
    fn editor(&self) -> Result<Editor> {
        let written = written_value(&self.value).map_err(Error::unfit)?;
        let mut editor = Editor::new(&written.package);
        if let Some(page) = self.page.as_deref().and_then(Page::from_file) {
            editor = editor.apply(&Command::Open(page)).map_err(Error::rejection)?;
        }
        if let Some(selection) = self.selection.as_deref().and_then(ThingRef::from_identity) {
            editor = editor.apply(&Command::Select(Some(selection))).map_err(Error::rejection)?;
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
            ("files", wire::files_json(&files)),
            (
                "lines",
                Json::Object(lines.into_iter().map(|(identity, line)| (identity, text(&line))).collect()),
            ),
            ("page", self.page.as_deref().map_or(Json::Null, text)),
            ("selection", self.selection.as_deref().map_or(Json::Null, text)),
            ("diagnostics", wire::diagnostics_json(&crate::check::check_package(&written.package))),
            ("unsupported", wire::diagnostics_json(&Program::unimplemented(&written.package))),
        ]))
    }
}
