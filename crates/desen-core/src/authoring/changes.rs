//! The verified change journal of a session (shared agent pipeline, item
//! 7): the transactions accepted since `open`, closed into numbered
//! checkpoints that a host can show or save while the work goes on.
//!
//! An accepted transaction is pending. After it, every pending transaction
//! closes into one new checkpoint when the accepted document's files differ
//! from the last checkpoint's (the opened document's before the first) and
//! all of these hold for it at once:
//!
//! 1. It is runnable, as `check` answers: its whole package has no error
//!    and no use of a construct this engine build does not run. This is not
//!    judged against the last checkpoint: an error or unsupported use the
//!    opened document already has keeps every checkpoint closed until a
//!    transaction removes it.
//! 2. The session's [`review`], the same as `review` answers (the opened
//!    document to the accepted one, with the commands accepted since), has
//!    no blocking finding.
//! 3. The checkpoint's commands, encoded as the API's commands and read
//!    back, run as one atomic transaction with the general `run-commands`
//!    from the last checkpoint's document, page and selection, give files
//!    of the same SHA-256 and length and the same page and selection as the
//!    accepted document. They are each pending transaction's commands after
//!    an `open` and a `select` of the page and selection it started in.
//!
//! Otherwise they stay pending, and a later transaction may complete them:
//! no checkpoint holds part of a transaction or a document these rules
//! refuse. The editor's commands, previews and drafts are not held to them
//! (08 §8.4, §11); only the journal is. Why they wait is kept: the blocking
//! findings, the rule that could not hold (a non-runnable document with
//! every error and unsupported use of its package), and, to explain it,
//! the errors and unsupported uses the last checkpoint's document does not
//! have, their places followed through the pending transactions' identity
//! moves (08 §8.4 item 4). An accepted command is checked only where it
//! wrote: an error it made elsewhere, or a hole it left, is new here. The
//! work scope is not judged again, since a transaction it refuses is never
//! accepted. A checkpoint names the files its commands change, by SHA-256
//! and byte length before and after, and the nodes they add, remove and
//! change, by the work scope's structural difference. The change set
//! composes every checkpoint from the opened document, verified by the same
//! replay; it refuses while its end, the last checkpoint's document or the
//! opened one, is not runnable.
//!
//! The journal keeps one request's bytes of checkpoints and pending
//! commands, and an engine collection's entries. Past them it keeps
//! nothing, and `changes` and `change-set` refuse until `open`.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::review::{Finding, Provenance, review};
use super::scope::{self, Change};
use super::wire::{self, Error, Result, object, text};
use super::{CommandTransaction, Document, JOURNAL_BYTES, Journal, findings_json, review_json};
use crate::base::hash::WordSet;
use crate::base::json::Json;
use crate::base::sha256::{Digest, sha256, to_hex};
use crate::compile::Program;
use crate::diag::Diagnostic;
use crate::editor::{self, Command, IdentityMap, Page, ThingRef, new_diagnostics};
use crate::eval::limits::COLLECTION_ENTRIES;
use crate::eval::package_map::{Written, written_value};
use crate::syntax::document::{Content, Package};
use crate::value::Value;

const OVERFLOW: &str = "The changes accepted since `open` passed the change journal's budget; reopen the document to journal the changes after it.";
const NOT_RUNNABLE: &str = "The document is not runnable: its whole package has an error or a use of a construct this engine build does not run.";

/// A file's bytes as a change names them: a text file's UTF-8 bytes or
/// another file's own.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    sha256: Digest,
    bytes: usize,
}

impl Stamp {
    fn of(content: &Content) -> Self {
        let bytes: &[u8] = match content {
            Content::Text(source) => source.as_bytes(),
            Content::File(file) => file.bytes(),
        };
        Stamp { sha256: sha256(bytes), bytes: bytes.len() }
    }

    fn json(&self) -> Json {
        object(vec![("sha256", text(&to_hex(&self.sha256))), ("bytes", Json::Number(self.bytes as f64))])
    }
}

/// A document a checkpoint starts or ends at, and what the rules read: its
/// files, and the errors and unsupported uses of its whole package.
struct Point {
    document: Document,
    files: BTreeMap<String, Stamp>,
    errors: Vec<Diagnostic>,
    unsupported: Vec<Diagnostic>,
}

impl Point {
    fn new(document: &Document, written: &Written) -> Result<Point> {
        let (files, _) = document.print(written)?;
        let (diagnostics, _) = crate::check::checked(&written.package);
        Ok(Point {
            document: document.clone(),
            files: files.iter().map(|(path, content)| (path.clone(), Stamp::of(content))).collect(),
            errors: diagnostics.iter().filter(|d| d.is_error()).cloned().collect(),
            unsupported: Program::unimplemented(&written.package),
        })
    }

    /// Refuses unless the document is runnable, as `check` answers, with
    /// every error and unsupported use of its whole package.
    fn runnable(&self) -> Result<()> {
        if super::runnable(&self.errors, &self.unsupported) {
            return Ok(());
        }
        let found = self.errors.iter().chain(&self.unsupported).cloned().collect();
        Err(Error::diagnostics("not-runnable", NOT_RUNNABLE, found))
    }
}

/// Why the pending transactions did not close after the last one.
#[derive(Default)]
struct Status {
    blocking: Vec<Finding>,
    /// The errors and unsupported uses the last checkpoint's document does
    /// not have: what the pending transactions broke, which explains a
    /// non-runnable document but is not itself a rule.
    errors: Vec<Diagnostic>,
    unsupported: Vec<Diagnostic>,
    /// A rule that could not hold, as an error without a draft: the review
    /// journal is full, the document is not runnable, or the replay was
    /// refused or gave other files.
    refusal: Option<Error>,
}

impl Status {
    fn holds(&self) -> bool {
        self.blocking.is_empty() && self.refusal.is_none()
    }
}

/// `error` as why the pending transactions wait, without the draft that a
/// refused replay's error carries.
fn reason(error: Error) -> Error {
    Error { draft: None, ..error }
}

/// The change journal of one opened document.
pub(super) struct Changes {
    opened: Rc<Point>,
    /// The last checkpoint's end, or the opened document.
    last: Rc<Point>,
    /// The closed checkpoints' records, in order of their sequences.
    checkpoints: Vec<Json>,
    /// The accepted transactions the checkpoints cover.
    covered: usize,
    /// The pending transactions' commands, composed in order.
    pending: Vec<Value>,
    transactions: usize,
    /// How the pending transactions moved identities, composed.
    moves: IdentityMap,
    /// How the checkpoints moved identities from the opened document.
    through: IdentityMap,
    status: Status,
    /// The encoded bytes and entries of the checkpoints, and the heap
    /// bytes of the pending commands.
    bytes: usize,
    entries: usize,
    pending_bytes: usize,
    /// Why the journal keeps nothing more.
    stopped: Option<(&'static str, String)>,
}

/// `transaction`'s commands as a checkpoint runs them: after an `open` of
/// the page and a `select` of the selection it started in on `before`, the
/// document it ran on, so they run the same after any other commands.
pub(super) fn composed(before: &Value, transaction: &CommandTransaction) -> Result<Vec<Value>> {
    let page = transaction.page.as_deref().map(Value::text);
    let selection = transaction.selection.as_deref().map(Value::text);
    let (page, selection) =
        editor::command_context(before, selection.as_ref(), page.as_ref()).map_err(Error::eval)?;
    let Value::List(commands) = &transaction.commands else {
        return Err(Error::new("invalid-transaction", "A command transaction needs a list."));
    };
    let mut composed = Vec::with_capacity(commands.len() + 2);
    if let Some(page) = page.as_deref().and_then(Page::from_file) {
        composed.push(editor::command_value(&Command::Open(page)));
    }
    let selection = selection.as_deref().and_then(ThingRef::from_identity);
    composed.push(editor::command_value(&Command::Select(selection)));
    composed.extend(commands.iter().cloned());
    Ok(composed)
}

/// The `after` of `changes`: a checkpoint's sequence, or 0, the default,
/// for all of them.
pub(super) fn after(request: &Json) -> Result<usize> {
    match request.get("after") {
        None | Some(Json::Null) => Ok(0),
        Some(Json::Number(after))
            if *after >= 0.0 && after.fract() == 0.0 && *after <= 9_007_199_254_740_991.0 =>
        {
            Ok(*after as usize)
        }
        _ => Err(Error::new("invalid-request", "`after` is a checkpoint's sequence: a whole number from 0.")),
    }
}

impl Changes {
    /// The journal of the document `open` read, as `written`.
    pub(super) fn open(document: &Document, written: &Written) -> Result<Changes> {
        let opened = Rc::new(Point::new(document, written)?);
        Ok(Changes {
            last: opened.clone(),
            opened,
            checkpoints: Vec::new(),
            covered: 0,
            pending: Vec::new(),
            transactions: 0,
            moves: IdentityMap::default(),
            through: IdentityMap::default(),
            status: Status::default(),
            bytes: 0,
            entries: 0,
            pending_bytes: 0,
            stopped: None,
        })
    }

    fn usable(&self) -> Result<()> {
        match self.stopped {
            Some((code, ref message)) => Err(Error::new(code, message.clone())),
            None => Ok(()),
        }
    }

    /// Keeps nothing more: every later read refuses with `code`.
    fn stop(&mut self, code: &'static str, message: String) {
        self.checkpoints = Vec::new();
        self.pending = Vec::new();
        self.moves = IdentityMap::default();
        self.through = IdentityMap::default();
        self.status = Status::default();
        self.stopped = Some((code, message));
    }

    /// Adds one accepted transaction, as [`composed`] made it, which moved
    /// identities by `moves`.
    pub(super) fn record(&mut self, commands: Result<Vec<Value>>, moves: &IdentityMap) {
        if self.stopped.is_some() {
            return;
        }
        let commands = match commands {
            Ok(commands) => commands,
            Err(error) => return self.stop(error.code, error.message),
        };
        let mut seen = WordSet::default();
        let bytes = commands
            .iter()
            .fold(self.pending_bytes, |bytes, command| bytes.saturating_add(command.heap_bytes(&mut seen)));
        let entries = self.pending.len().saturating_add(commands.len());
        if self.bytes.saturating_add(bytes) > JOURNAL_BYTES
            || self.entries.saturating_add(entries) > COLLECTION_ENTRIES
        {
            return self.stop("changes-overflow", OVERFLOW.to_string());
        }
        self.pending_bytes = bytes;
        self.pending.extend(commands);
        self.transactions += 1;
        self.moves.then(moves);
    }

    /// Closes the pending transactions into a checkpoint when the session's
    /// `accepted` document passes the rules, with the session's
    /// `provenance` and review `journal`; otherwise keeps why not.
    pub(super) fn settle(&mut self, accepted: &Document, provenance: &Provenance, journal: &Journal) {
        if self.stopped.is_some() || self.transactions == 0 {
            return;
        }
        self.status = match self.attempt(accepted, provenance, journal) {
            Ok(status) => status,
            Err(error) => Status { refusal: Some(reason(error)), ..Status::default() },
        };
    }

    fn attempt(&mut self, accepted: &Document, provenance: &Provenance, journal: &Journal) -> Result<Status> {
        let mut status = Status::default();
        if accepted.value.same(&self.last.document.value) {
            // Nothing to close: they join the next checkpoint.
            return Ok(status);
        }
        let written = written_value(&accepted.value).map_err(Error::unfit)?;
        let end = Point::new(accepted, &written)?;
        if end.files == self.last.files {
            return Ok(status);
        }
        let findings = if journal.full {
            status.refusal = Some(Error::new(
                "journal-overflow",
                "The commands accepted since `open` passed the review journal's byte budget.",
            ));
            Vec::new()
        } else {
            review(provenance, &written.package, &journal.commands)
        };
        status.blocking = findings.iter().filter(|finding| finding.blocking).cloned().collect();
        let fresh = |after: &[Diagnostic], before: &[Diagnostic]| -> Vec<Diagnostic> {
            new_diagnostics(after, before, &self.moves).into_iter().cloned().collect()
        };
        status.errors = fresh(&end.errors, &self.last.errors);
        status.unsupported = fresh(&end.unsupported, &self.last.unsupported);
        if status.refusal.is_none() {
            status.refusal = end.runnable().err();
        }
        if !status.holds() {
            return Ok(status);
        }
        let commands = wire::commands_json(&Value::list(self.pending.clone()))?;
        if let Err(error) = replay(&self.last, &commands, &end) {
            status.refusal = Some(reason(error));
            return Ok(status);
        }
        let before = written_value(&self.last.document.value).map_err(Error::unfit)?.package;
        let difference = scope::difference(&before, &written.package, &self.moves);
        let sequence = self.checkpoints.len() + 1;
        let checkpoint = record(
            sequence,
            self.transactions,
            commands,
            &self.last,
            &end,
            &difference,
            review_json(&findings),
        );
        self.close(checkpoint, end);
        Ok(Status::default())
    }

    /// Keeps `checkpoint`, which ends at `end`, in place of the pending
    /// transactions it covers.
    fn close(&mut self, checkpoint: Json, end: Point) {
        let entries = ["commands", "files", "added", "removed", "changed"]
            .iter()
            .map(|field| match checkpoint.get(field) {
                Some(Json::Array(items)) => items.len(),
                _ => 0,
            })
            .fold(self.entries, usize::saturating_add);
        let bytes = self.bytes.saturating_add(checkpoint.to_text().len());
        if bytes > JOURNAL_BYTES || entries > COLLECTION_ENTRIES {
            return self.stop("changes-overflow", OVERFLOW.to_string());
        }
        self.bytes = bytes;
        self.entries = entries;
        self.checkpoints.push(checkpoint);
        self.covered += self.transactions;
        self.through.then(&self.moves);
        self.last = Rc::new(end);
        self.pending = Vec::new();
        self.pending_bytes = 0;
        self.transactions = 0;
        self.moves = IdentityMap::default();
    }

    /// `changes`: the checkpoints after the sequence `after`, and the
    /// pending transactions with why they are not closed.
    pub(super) fn since(&self, after: usize) -> Result<Json> {
        self.usable()?;
        let last = self.checkpoints.len();
        let checkpoints = self.checkpoints.get(after..).ok_or_else(|| {
            Error::new(
                "unknown-checkpoint",
                format!("This session has no checkpoint {after}; its last checkpoint is {last}."),
            )
        })?;
        let status = &self.status;
        let refusal = status.refusal.as_ref().map_or(Json::Null, |error| {
            object(vec![
                ("code", text(error.code)),
                ("message", text(&error.message)),
                ("diagnostics", error.diagnostics.clone()),
            ])
        });
        let pending = object(vec![
            ("transactions", Json::Number(self.transactions as f64)),
            ("blocking", findings_json(&status.blocking)),
            ("errors", wire::diagnostics_json(&status.errors)),
            ("unsupported", wire::diagnostics_json(&status.unsupported)),
            ("refusal", refusal),
        ]);
        Ok(object(vec![
            ("sequence", Json::Number(last as f64)),
            ("checkpoints", Json::Array(checkpoints.to_vec())),
            ("pending", pending),
        ]))
    }

    /// `change-set`: every checkpoint composed into one record from the
    /// opened document, whose package is `baseline`, verified by replay.
    /// It refuses while its end, the last checkpoint's document or the
    /// opened one, is not runnable.
    pub(super) fn change_set(&self, baseline: &Package) -> Result<Json> {
        self.usable()?;
        self.last.runnable()?;
        let commands = self
            .checkpoints
            .iter()
            .flat_map(|checkpoint| match checkpoint.get("commands") {
                Some(Json::Array(commands)) => commands.clone(),
                _ => Vec::new(),
            })
            .collect();
        let commands = Json::Array(commands);
        replay(&self.opened, &commands, &self.last)?;
        let last = written_value(&self.last.document.value).map_err(Error::unfit)?.package;
        let difference = scope::difference(baseline, &last, &self.through);
        let review = self
            .checkpoints
            .last()
            .and_then(|last| last.get("review"))
            .cloned()
            .unwrap_or_else(|| review_json(&[]));
        Ok(record(
            self.checkpoints.len(),
            self.covered,
            commands,
            &self.opened,
            &self.last,
            &difference,
            review,
        ))
    }
}

/// Refuses unless `commands`, read back as an `apply`'s commands and run as
/// one atomic transaction from `from`'s document in its page and
/// selection, give `to`'s files, page and selection.
fn replay(from: &Point, commands: &Json, to: &Point) -> Result<()> {
    let commands = wire::read_commands(commands)?;
    let page = from.document.page.as_deref().map(Value::text);
    let selection = from.document.selection.as_deref().map(Value::text);
    let replayed = from.document.run_commands(&commands, true, selection.as_ref(), page.as_ref())?;
    let written = written_value(&replayed.value).map_err(Error::unfit)?;
    let (files, _) = replayed.print(&written)?;
    let same = files.len() == to.files.len()
        && files.iter().all(|(path, content)| to.files.get(path) == Some(&Stamp::of(content)))
        && replayed.page == to.document.page
        && replayed.selection == to.document.selection;
    if same {
        Ok(())
    } else {
        Err(Error::new(
            "replay-differs",
            "The composed commands, replayed from the last checkpoint, do not give the accepted document.",
        ))
    }
}

/// The record of the change from `from` to `to` made by `commands`, which
/// start in `from`'s page and selection: its `sequence`, the accepted
/// `transactions` it covers, the `files` it changes, the nodes of
/// `difference` it has `added`, `removed` and `changed`, and its `review`.
fn record(
    sequence: usize,
    transactions: usize,
    commands: Json,
    from: &Point,
    to: &Point,
    difference: &[(Change, String)],
    review: Json,
) -> Json {
    let nodes = |kind: Change| {
        Json::Array(
            difference
                .iter()
                .filter(|(change, _)| *change == kind)
                .map(|(_, identity)| text(identity))
                .collect(),
        )
    };
    let paths: BTreeSet<&String> = from.files.keys().chain(to.files.keys()).collect();
    let files = paths
        .into_iter()
        .filter_map(|path| {
            let (before, after) = (from.files.get(path), to.files.get(path));
            (before != after).then(|| {
                object(vec![
                    ("path", text(path)),
                    ("before", before.map_or(Json::Null, Stamp::json)),
                    ("after", after.map_or(Json::Null, Stamp::json)),
                ])
            })
        })
        .collect();
    object(vec![
        ("sequence", Json::Number(sequence as f64)),
        ("transactions", Json::Number(transactions as f64)),
        ("commands", commands),
        ("page", from.document.page.as_deref().map_or(Json::Null, text)),
        ("selection", from.document.selection.as_deref().map_or(Json::Null, text)),
        ("files", Json::Array(files)),
        ("added", nodes(Change::Added)),
        ("removed", nodes(Change::Removed)),
        ("changed", nodes(Change::Changed)),
        ("review", review),
    ])
}
