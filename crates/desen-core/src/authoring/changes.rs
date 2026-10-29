//! The verified change journal of a session (shared agent pipeline, item
//! 7): the transactions accepted since `open`, closed into numbered
//! checkpoints that a host can show or save while the work goes on.
//!
//! An accepted transaction is pending. With it, every pending transaction
//! closes into one new checkpoint when the accepted document's files differ
//! from the last checkpoint's (the journal's base before the first) and
//! all of these hold for it at once:
//!
//! 1. Its files open again: read by `open`'s own reader, every file is
//!    read into the document, each within its size limit (02 §2 item 6,
//!    D6008). So a checkpoint, and with it a change set or a host's save,
//!    never holds a file a fresh open refuses, and the limits are exactly
//!    the ones every open applies.
//! 2. It is runnable, as `check` answers: its whole package has no error
//!    and no use of a construct this engine build does not run. This is not
//!    judged against the last checkpoint: an error or unsupported use the
//!    opened document already has keeps every checkpoint closed until a
//!    transaction removes it.
//! 3. The session's [`review`], the same as `review` answers (the opened
//!    document to the accepted one), has no blocking finding.
//! 4. The checkpoint's commands, encoded as the API's commands and read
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
//! findings, the rule that could not hold (files a fresh open refuses, with
//! the reader's diagnostics, or a non-runnable document with every error
//! and unsupported use of its package), and, to explain it,
//! the errors and unsupported uses the last checkpoint's document does not
//! have, their places followed through the pending transactions' identity
//! moves (08 §8.4 item 4). An accepted command is checked only where it
//! wrote: an error it made elsewhere, or a hole it left, is new here. The
//! work scope is not judged again, since a transaction it refuses is never
//! accepted. A checkpoint names the files its commands change, by SHA-256
//! and byte length before and after, and the nodes they add, remove and
//! change, by the work scope's structural difference. The change set
//! composes every checkpoint from the journal's base, verified by the same
//! replay; it refuses while its end, the last checkpoint's document or the
//! base, is not runnable.
//!
//! The journal holds the changes since its base: the opened document, or
//! the end of the last checkpoint a host acknowledged as durably stored
//! ([`Changes::acknowledge`]). Acknowledging drops the checkpoints up to it
//! and makes its end the base the later checkpoints and the change set
//! compose from; sequences keep counting, and the accepted document and the
//! pending transactions stay.
//!
//! The journal holds, within one request's bytes and an engine
//! collection's entries, the checkpoints after the base and the pending
//! transactions, each by one measure: the encoded bytes and list entries of
//! its record. The pending transactions count as the record they would
//! close into with the last one, each transaction's commands encoded once,
//! as the API encodes them, and read back by the API's own reader when it
//! comes. A transaction is refused before it is accepted
//! ([`Changes::step`]) when its encoding does not read back, when that
//! record would not fit the budget even with no checkpoint held, and when
//! it would not fit beside the checkpoints held; only the last refusal
//! frees once a host saves and acknowledges them. So nothing is accepted
//! that the journal cannot hold, nothing it holds is dropped
//! unacknowledged, and every pending tail it holds closes once its document
//! is repaired by a transaction that fits.
//!
//! The review reads the unnamed records of the pending transactions that
//! are still open ([`follow`]), each followed by the trace of the run that
//! accepted its transaction, not every command since `open`: a
//! checkpoint closes only without a blocking finding, and `unnamed-add`,
//! the one finding read from commands, is always blocking, so no command of
//! a closed checkpoint has one. Its other findings read the documents and
//! the session's [`Provenance`], which no acknowledgement changes.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::review::{Finding, Provenance, Trace, Unnamed, follow, review};
use super::scope::{self, Change};
use super::wire::{self, Error, Result, object, text};
use super::{CommandTransaction, Document, JOURNAL_BYTES, findings_json, review_json};
use crate::base::json::Json;
use crate::base::sha256::{Digest, sha256, to_hex};
use crate::compile::Program;
use crate::diag::Diagnostic;
use crate::editor::{self, Command, IdentityMap, Page, new_diagnostics};
use crate::eval::limits::COLLECTION_ENTRIES;
use crate::eval::package_map::{Written, written_value};
use crate::syntax::document::Content;
use crate::value::Value;

const HELD: &str = "This transaction would pass the change journal's budget beside the checkpoints it holds, so nothing was accepted. The journal holds the changes after the last acknowledged save: once a host saves the change set and acknowledges it, those checkpoints leave the budget. A session that no host saves cannot free them; read change-set and inspect, and continue in a new session opened from those files.";
const LARGE: &str = "This transaction would make the change its pending transactions close into larger than one checkpoint can hold (one request's bytes and an engine collection's entries, its commands encoded as the API encodes them), so nothing was accepted, and no acknowledgement makes room for it. Send a smaller transaction, such as one that repairs what keeps the pending transactions from closing.";
const UNREADABLE: &str = "This transaction's commands, encoded as the API encodes them, do not read back, so the change journal could never replay it and nothing was accepted";
const NOT_RUNNABLE: &str = "The document is not runnable: its whole package has an error or a use of a construct this engine build does not run.";
const NOT_OPENABLE: &str = "The document's files do not open again: a fresh open reads a diagnostic in them, such as a file past its size limit.";

/// A file's bytes as a change names them: a text file's UTF-8 bytes or
/// another file's own.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    sha256: Digest,
    bytes: usize,
}

impl Stamp {
    fn of(content: &Content) -> Option<Self> {
        let bytes = content.bytes()?;
        Some(Stamp { sha256: sha256(bytes), bytes: bytes.len() })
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
        Point::printed(document, written, &files)
    }

    /// The point of `document`, which `written` reads and prints as `files`.
    fn printed(document: &Document, written: &Written, files: &BTreeMap<String, Content>) -> Result<Point> {
        let (diagnostics, _) = crate::check::checked_with(&written.package, &document.context);
        Ok(Point {
            document: document.clone(),
            files: files
                .iter()
                .map(|(path, content)| {
                    let stamp = Stamp::of(content).ok_or_else(|| {
                        Error::new("unreadable-file", "A package file has no available bytes.")
                    })?;
                    Ok((path.clone(), stamp))
                })
                .collect::<Result<_>>()?,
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

/// Refuses unless `files` open again, read by `open`'s own reader: every
/// one read into the document, within its size limit (02 §2 item 6), with
/// the reader's diagnostics.
fn openable(files: BTreeMap<String, Content>) -> Result<()> {
    super::read_package(files.into_iter().collect())
        .map(drop)
        .map_err(|diagnostics| Error::diagnostics("not-openable", NOT_OPENABLE, diagnostics))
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
    /// A rule that could not hold, as an error without a draft: a fresh
    /// open refuses the document's files, the document is not runnable, or
    /// the replay was refused or gave other files.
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

/// The refusal of a transaction the journal cannot hold, and why.
fn full(why: &str) -> Error {
    Error::new("journal-full", why)
}

/// `commands`, one transaction's composed commands, as the API encodes
/// them, refused unless the API's own reader reads them back: every
/// encoding limit, such as the code points of a value's `$desen` source,
/// is the reader's.
fn encoded(commands: &[Value]) -> Result<Vec<Json>> {
    let unreadable = |error: Error| Error {
        code: "journal-full",
        message: format!("{UNREADABLE} ({}).", error.message),
        diagnostics: error.diagnostics,
        draft: None,
    };
    let encoded = wire::commands_json(&Value::list(commands.to_vec())).map_err(unreadable)?;
    wire::read_commands(&encoded).map_err(unreadable)?;
    match encoded {
        Json::Array(commands) => Ok(commands),
        _ => Err(Error::new("internal-error", "Encoded commands are not a list.")),
    }
}

/// The list entries of a record, as the journal counts them.
fn entries(record: &Json) -> usize {
    ["commands", "files", "added", "removed", "changed"]
        .iter()
        .map(|field| list(record, field).len())
        .fold(0, usize::saturating_add)
}

/// `record`, whose `commands` are empty, with `commands` instead.
fn with_commands(record: Json, commands: Vec<Json>) -> Json {
    match record {
        Json::Object(mut fields) => {
            for (name, value) in &mut fields {
                if name.as_str() == "commands" {
                    *value = Json::Array(commands);
                    break;
                }
            }
            Json::Object(fields)
        }
        record => record,
    }
}

/// A closed checkpoint the journal holds.
struct Closed {
    record: Json,
    /// How its commands moved identities from the checkpoint before it.
    moves: IdentityMap,
    /// The accepted transactions it covers.
    transactions: usize,
    /// Its encoded bytes and the entries of its lists.
    bytes: usize,
    entries: usize,
}

impl Closed {
    fn commands(&self) -> impl Iterator<Item = &Json> {
        list(&self.record, "commands").iter()
    }
}

/// The items of the list `field` of a record; none when it has no list.
fn list<'a>(record: &'a Json, field: &str) -> &'a [Json] {
    match record.get(field) {
        Some(Json::Array(items)) => items,
        _ => &[],
    }
}

/// The change journal of one opened document.
pub(super) struct Changes {
    /// The journal's base: the end of the last acknowledged checkpoint, or
    /// the opened document.
    base: Rc<Point>,
    /// The sequence of the checkpoint the base is; 0 for the opened
    /// document.
    acknowledged: usize,
    /// The last checkpoint's end, or the base.
    last: Rc<Point>,
    /// The checkpoints after the base, in order of their sequences.
    checkpoints: Vec<Closed>,
    /// How those checkpoints moved identities from the base, composed.
    through: IdentityMap,
    /// The pending transactions' commands, composed in order and encoded
    /// as the API encodes them, and their encoded bytes.
    pending: Vec<Json>,
    pending_bytes: usize,
    transactions: usize,
    /// How the pending transactions moved identities, composed.
    moves: IdentityMap,
    status: Status,
    /// The unnamed records of the pending transactions still open.
    unnamed: Vec<Unnamed>,
    /// The encoded bytes and list entries of the checkpoints held.
    bytes: usize,
    entries: usize,
}

/// What accepting one more transaction does to the journal, worked out
/// before the session accepts it ([`Changes::step`]) and kept once it has
/// ([`Changes::keep`]).
pub(super) struct Step {
    /// The new transaction's commands, encoded, and the encoded bytes of
    /// the pending commands with them.
    commands: Vec<Json>,
    pending_bytes: usize,
    /// How the pending transactions, the new one last, moved identities.
    moves: IdentityMap,
    unnamed: Vec<Unnamed>,
    /// The record the pending transactions, the new one last, close into
    /// here, its `commands` left empty, and its encoded bytes and entries
    /// with them.
    record: Json,
    bytes: usize,
    entries: usize,
    outcome: Outcome,
}

enum Outcome {
    /// The pending transactions wait, for these reasons.
    Wait(Status),
    /// They close into the step's record, which ends at this point.
    Close(Point),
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
    let selected = selection.map_or(Command::Select(None), Command::SelectNode);
    composed.push(editor::command_value(&selected));
    composed.extend(commands.iter().cloned());
    Ok(composed)
}

/// The `after` of `changes`: a checkpoint's sequence; none, the default,
/// for every checkpoint the journal holds.
pub(super) fn after(request: &Json) -> Result<Option<usize>> {
    match request.get("after") {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Number(after))
            if *after >= 0.0 && after.fract() == 0.0 && *after <= 9_007_199_254_740_991.0 =>
        {
            Ok(Some(*after as usize))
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
            base: opened,
            acknowledged: 0,
            checkpoints: Vec::new(),
            through: IdentityMap::default(),
            pending: Vec::new(),
            pending_bytes: 0,
            transactions: 0,
            moves: IdentityMap::default(),
            status: Status::default(),
            unnamed: Vec::new(),
            bytes: 0,
            entries: 0,
        })
    }

    /// A complete merged document durably stored by its host. All pending
    /// transactions must have been excluded before preparing this base.
    pub(super) fn saved(document: &Document, written: &Written, sequence: usize) -> Result<Changes> {
        let mut changes = Self::open(document, written)?;
        changes.acknowledged = sequence;
        Ok(changes)
    }

    /// The sequence of the last checkpoint; the base's when none is held.
    fn sequence(&self) -> usize {
        self.acknowledged + self.checkpoints.len()
    }

    /// Whether the journal holds `bytes` and `entries` more.
    fn fits(&self, bytes: usize, entries: usize) -> bool {
        self.bytes.saturating_add(bytes) <= JOURNAL_BYTES
            && self.entries.saturating_add(entries) <= COLLECTION_ENTRIES
    }

    /// What one more accepted transaction, its `commands` as [`composed`]
    /// made them, does to the journal: the session's `accepted` document
    /// after it, which moved identities by `moves`, `trace`, what the run
    /// that accepted it read of its commands, and the session's
    /// `provenance` followed through it. It refuses, before the session
    /// accepts anything, when the transaction's encoding does not read
    /// back, and when the record the pending transactions close into with
    /// it would not fit the budget: alone, or beside the checkpoints held.
    pub(super) fn step(
        &self,
        commands: Result<Vec<Value>>,
        moves: &IdentityMap,
        trace: &Trace,
        accepted: &Document,
        provenance: &Provenance,
        scope: Option<&super::scope::WorkScope>,
    ) -> Result<Step> {
        let commands = commands?;
        let encoded = encoded(&commands)?;
        let pending_bytes = encoded
            .iter()
            .fold(self.pending_bytes, |bytes, command| bytes.saturating_add(command.to_text().len()));
        let count = self.pending.len().saturating_add(encoded.len());
        let unnamed = follow(&self.unnamed, trace, moves);
        let mut composed = self.moves.clone();
        composed.then(moves);
        let (outcome, record) = self
            .attempt(accepted, provenance, scope, &unnamed, &encoded, &composed)
            .unwrap_or_else(|error| {
                let waiting = Status { refusal: Some(reason(error)), ..Status::default() };
                (Outcome::Wait(waiting), self.unchanged())
            });
        // The commands join the record's empty list, comma separated.
        let bytes =
            record.to_text().len().saturating_add(pending_bytes).saturating_add(count.saturating_sub(1));
        let entries = entries(&record).saturating_add(count);
        if bytes > JOURNAL_BYTES || entries > COLLECTION_ENTRIES {
            return Err(full(LARGE));
        }
        if !self.fits(bytes, entries) {
            return Err(full(HELD));
        }
        Ok(Step {
            commands: encoded,
            pending_bytes,
            moves: composed,
            unnamed,
            record,
            bytes,
            entries,
            outcome,
        })
    }

    /// Keeps `step`, once the session has accepted its transaction.
    pub(super) fn keep(&mut self, step: Step) {
        match step.outcome {
            Outcome::Close(end) => {
                let mut commands = std::mem::take(&mut self.pending);
                commands.extend(step.commands);
                let closed = Closed {
                    record: with_commands(step.record, commands),
                    moves: step.moves,
                    transactions: self.transactions + 1,
                    bytes: step.bytes,
                    entries: step.entries,
                };
                self.bytes = self.bytes.saturating_add(closed.bytes);
                self.entries = self.entries.saturating_add(closed.entries);
                self.through.then(&closed.moves);
                self.checkpoints.push(closed);
                self.last = Rc::new(end);
                self.pending_bytes = 0;
                self.transactions = 0;
                self.moves = IdentityMap::default();
                self.status = Status::default();
                self.unnamed = Vec::new();
            }
            Outcome::Wait(status) => {
                self.pending.extend(step.commands);
                self.pending_bytes = step.pending_bytes;
                self.transactions += 1;
                self.moves = step.moves;
                self.status = status;
                self.unnamed = step.unnamed;
            }
        }
    }

    /// The record of pending transactions that change no file, its
    /// `commands` left empty.
    fn unchanged(&self) -> Json {
        let (sequence, transactions) = (self.sequence() + 1, self.transactions + 1);
        record(sequence, transactions, Json::Array(Vec::new()), &self.last, &self.last, &[], review_json(&[]))
    }

    /// Whether the pending commands with the new transaction's `commands`,
    /// which moved identities by `moves` since the last checkpoint and
    /// gave the `accepted` document, close into a checkpoint, with the
    /// session's `provenance` and the `unnamed` records still open for the
    /// review; and the record they close into here, its `commands` left
    /// empty.
    fn attempt(
        &self,
        accepted: &Document,
        provenance: &Provenance,
        scope: Option<&super::scope::WorkScope>,
        unnamed: &[Unnamed],
        commands: &[Json],
        moves: &IdentityMap,
    ) -> Result<(Outcome, Json)> {
        if accepted.value.same(&self.last.document.value) {
            // Nothing to close: they join the next checkpoint.
            return Ok((Outcome::Wait(Status::default()), self.unchanged()));
        }
        let written = written_value(&accepted.value).map_err(Error::unfit)?;
        let (files, _) = accepted.print(&written)?;
        let end = Point::printed(accepted, &written, &files)?;
        if end.files == self.last.files {
            return Ok((Outcome::Wait(Status::default()), self.unchanged()));
        }
        let records: Vec<Value> = unnamed.iter().map(Unnamed::record).collect();
        let findings = review(provenance, &written.package, &records, scope);
        let before = written_value(&self.last.document.value).map_err(Error::unfit)?.package;
        let difference = scope::difference(&before, &written.package, moves);
        let record = record(
            self.sequence() + 1,
            self.transactions + 1,
            Json::Array(Vec::new()),
            &self.last,
            &end,
            &difference,
            review_json(&findings),
        );
        let fresh = |after: &[Diagnostic], before: &[Diagnostic]| -> Vec<Diagnostic> {
            new_diagnostics(after, before, moves).into_iter().cloned().collect()
        };
        let mut status = Status {
            blocking: findings.iter().filter(|finding| finding.blocking).cloned().collect(),
            errors: fresh(&end.errors, &self.last.errors),
            unsupported: fresh(&end.unsupported, &self.last.unsupported),
            refusal: openable(files).err().or_else(|| end.runnable().err()),
        };
        if !status.holds() {
            return Ok((Outcome::Wait(status), record));
        }
        let pending: Vec<&Json> = self.pending.iter().chain(commands).collect();
        if let Err(error) = replay(&self.last, &pending, &end) {
            status.refusal = Some(reason(error));
            return Ok((Outcome::Wait(status), record));
        }
        Ok((Outcome::Close(end), record))
    }

    /// Takes the change set up to the checkpoint `sequence` as durably
    /// stored: the checkpoints up to it leave the journal, and its end
    /// becomes the base that later checkpoints and the change set compose
    /// from. The accepted document, the pending transactions and the
    /// sequences of the checkpoints after it stay. A sequence the journal
    /// holds no checkpoint of, or one already acknowledged, is refused
    /// without a change.
    pub(super) fn acknowledge(&mut self, sequence: usize) -> Result<()> {
        let last = self.sequence();
        if sequence == 0 || sequence > last {
            return Err(Error::new(
                "unknown-checkpoint",
                format!("This session has no checkpoint {sequence}; its last checkpoint is {last}."),
            ));
        }
        if sequence <= self.acknowledged {
            return Err(Error::new(
                "acknowledged-checkpoint",
                format!(
                    "Checkpoint {sequence} is already acknowledged: the journal holds the changes after checkpoint {}.",
                    self.acknowledged
                ),
            ));
        }
        let count = sequence - self.acknowledged;
        let base =
            if count == self.checkpoints.len() { self.last.clone() } else { Rc::new(self.end_of(count)?) };
        for closed in self.checkpoints.drain(..count) {
            self.bytes = self.bytes.saturating_sub(closed.bytes);
            self.entries = self.entries.saturating_sub(closed.entries);
        }
        let mut through = IdentityMap::default();
        for closed in &self.checkpoints {
            through.then(&closed.moves);
        }
        self.through = through;
        self.base = base;
        self.acknowledged = sequence;
        Ok(())
    }

    /// The end of the first `count` checkpoints held, which are fewer than
    /// all of them: their commands replayed from the base, with each file
    /// as their records stamp it and the page and selection the next
    /// checkpoint starts in.
    fn end_of(&self, count: usize) -> Result<Point> {
        let (upto, rest) = self.checkpoints.split_at(count);
        let next = rest.first().ok_or_else(|| Error::new("internal-error", "No checkpoint follows."))?;
        let commands =
            wire::read_commands(&Json::Array(upto.iter().flat_map(Closed::commands).cloned().collect()))?;
        let page = self.base.document.page.as_deref().map(Value::text);
        let selection = self.base.document.selection.as_deref().map(Value::text);
        let replayed = self.base.document.replayed(&commands, selection.as_ref(), page.as_ref())?;
        let document = Document { transaction: None, moves: IdentityMap::default(), ..replayed };
        let written = written_value(&document.value).map_err(Error::unfit)?;
        let end = Point::new(&document, &written)?;
        let mut expected: BTreeMap<&str, Json> =
            self.base.files.iter().map(|(path, stamp)| (path.as_str(), stamp.json())).collect();
        for change in upto.iter().flat_map(|closed| list(&closed.record, "files")) {
            let Some(Json::String(path)) = change.get("path") else { continue };
            match change.get("after") {
                Some(Json::Null) | None => expected.remove(path.as_str()),
                Some(after) => expected.insert(path.as_str(), after.clone()),
            };
        }
        let files: BTreeMap<&str, Json> =
            end.files.iter().map(|(path, stamp)| (path.as_str(), stamp.json())).collect();
        let context = |field: &str, value: &Option<String>| {
            next.record.get(field) == Some(&value.as_deref().map_or(Json::Null, text))
        };
        if files != expected
            || !context("page", &end.document.page)
            || !context("selection", &end.document.selection)
        {
            return Err(Error::new(
                "replay-differs",
                "The acknowledged checkpoints, replayed from the journal's base, do not give their end.",
            ));
        }
        Ok(end)
    }

    /// `changes`: the checkpoints after the sequence `after`, every one the
    /// journal holds without it, and the pending transactions with why
    /// they are not closed.
    pub(super) fn since(&self, after: Option<usize>) -> Result<Json> {
        let last = self.sequence();
        let after = after.unwrap_or(self.acknowledged);
        if after < self.acknowledged {
            return Err(Error::new(
                "acknowledged-checkpoint",
                format!(
                    "The checkpoints up to {} are acknowledged as stored and no longer held; read those after it.",
                    self.acknowledged
                ),
            ));
        }
        let checkpoints = self.checkpoints.get(after - self.acknowledged..).ok_or_else(|| {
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
            ("acknowledged", Json::Number(self.acknowledged as f64)),
            ("checkpoints", Json::Array(checkpoints.iter().map(|closed| closed.record.clone()).collect())),
            ("pending", pending),
        ]))
    }

    /// `change-set`: every checkpoint the journal holds composed into one
    /// record from its base, verified by replay. It refuses while its end,
    /// the last checkpoint's document or the base, is not runnable.
    pub(super) fn change_set(&self) -> Result<Json> {
        self.last.runnable()?;
        let held: Vec<&Json> = self.checkpoints.iter().flat_map(Closed::commands).collect();
        replay(&self.base, &held, &self.last)?;
        let commands = Json::Array(held.into_iter().cloned().collect());
        let from = written_value(&self.base.document.value).map_err(Error::unfit)?.package;
        let to = written_value(&self.last.document.value).map_err(Error::unfit)?.package;
        let difference = scope::difference(&from, &to, &self.through);
        let review = self
            .checkpoints
            .last()
            .and_then(|last| last.record.get("review"))
            .cloned()
            .unwrap_or_else(|| review_json(&[]));
        let transactions = self.checkpoints.iter().map(|closed| closed.transactions).sum();
        Ok(record(self.sequence(), transactions, commands, &self.base, &self.last, &difference, review))
    }

    /// The files of the change set's end, the last checkpoint's document or
    /// the base, by path: what its record's `after` stamps hash.
    pub(super) fn end_files(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        let written = written_value(&self.last.document.value).map_err(Error::unfit)?;
        let (files, _) = self.last.document.print(&written)?;
        files
            .into_iter()
            .map(|(path, content)| {
                let bytes = content
                    .bytes()
                    .ok_or_else(|| Error::new("unreadable-file", "A package file has no available bytes."))?;
                Ok((path, bytes.to_vec()))
            })
            .collect()
    }

    /// The accepted transactions no checkpoint holds yet.
    pub(super) fn pending(&self) -> usize {
        self.transactions
    }

    /// Their unnamed records still open: the records `review` reads.
    pub(super) fn unnamed_records(&self) -> Vec<Value> {
        self.unnamed.iter().map(Unnamed::record).collect()
    }
}

/// Refuses unless `commands`, read back as an `apply`'s commands and run as
/// one atomic transaction from `from`'s document in its page and
/// selection, give `to`'s files, page and selection.
fn replay(from: &Point, commands: &[&Json], to: &Point) -> Result<()> {
    let commands = wire::read_command_list(commands)?;
    let page = from.document.page.as_deref().map(Value::text);
    let selection = from.document.selection.as_deref().map(Value::text);
    let replayed = from.document.replayed(&commands, selection.as_ref(), page.as_ref())?;
    let written = written_value(&replayed.value).map_err(Error::unfit)?;
    let (files, _) = replayed.print(&written)?;
    let same = files.len() == to.files.len()
        && files.iter().all(|(path, content)| {
            Stamp::of(content).is_some_and(|stamp| to.files.get(path) == Some(&stamp))
        })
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
