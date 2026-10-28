//! The IDE host of `desen api` and `desen mcp` (shared agent pipeline
//! decision, item 3; 09 §11). With `--package`, the process reads exactly
//! that folder before its first request, as every reader reads it, and
//! opens its session with the work scope of `--mode` and `--root`; the
//! session then offers every method but `open`. A save writes the
//! session's change set, up to its last checkpoint, back into that folder,
//! only while the folder holds what the host read at start or last wrote,
//! and writes only the files the change set changes, never over content it
//! did not expect (`folder.rs`). Once the folder holds the change set's
//! end, and only then, the host acknowledges it to the session, whose
//! change journal then holds only the changes after it: an end it wrote
//! once it is synced, verified against the disk as a whole and opened again
//! as the host opens it at start, an end the folder already held once the
//! folder still holds exactly what the host verified last. Beside the folder
//! the host writes only a save's own hidden staging folder, and it does not
//! start beside one that a stopped save left. Nothing else beside the
//! folder is read or written: not the bindings, a designer project's
//! history, an account or the network. Without `--package` the commands
//! own no files.

mod driver;
mod folder;
mod merge;
pub use driver::command as merge_command;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use desen_agent::context;
use desen_core::authoring::{
    ChangeSetFiles, MAX_REQUEST_BYTES, Methods, ScopeMode, Session, WorkScope, parse_request,
};
use desen_core::base::base64;
use desen_core::base::json::{self, Json};
use desen_core::base::sha256::{sha256, to_hex};
use desen_core::syntax::document::Content;

use folder::{Change, Failure, Files, Folder, Unreadable, differences};

/// What `--help` says of `--package`.
pub const HELP: &str = "With --package, the host reads that folder before the first request and opens it with the work scope of --mode and --root; it offers no open, and a save writes the verified change set back into that folder only.";

/// The host's save tool.
pub const SAVE: &str = "desen_save";

/// The version of the line API's host requests.
const HOST: f64 = 1.0;

/// What the save says when the folder is not as the host read or wrote it.
const STALE: &str = "The package folder changed since this host read or last saved it; nothing was written.";

/// What the save says when a file changed between its check and its step.
const STALE_STEP: &str = "The package folder changed while this host saved it";

/// What the save says when the folder it left does not open again.
const REOPEN: &str =
    "The package folder, as this save left it, does not open again, so nothing was acknowledged";

/// The folder and the work scope of `--package`, `--mode` and `--root`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub package: PathBuf,
    pub scope: WorkScope,
}

/// The host's options, `None` without `--package`. The scope is read by
/// core's own reader, so its defaults and refusals are core's.
pub fn parse_args(args: &[String]) -> Result<Option<Options>, String> {
    let (mut package, mut mode, mut roots) = (None, None, Vec::new());
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--package" => {
                let dir = rest.next().ok_or("--package needs a folder")?;
                if package.replace(PathBuf::from(dir)).is_some() {
                    return Err("more than one package folder".into());
                }
            }
            "--mode" => {
                let label = rest.next().ok_or("--mode needs `new`, `existing` or `selection`")?;
                let known = ScopeMode::ALL
                    .into_iter()
                    .find(|known| known.label() == label)
                    .ok_or_else(|| format!("unknown mode `{label}`; use `new`, `existing` or `selection`"))?;
                if mode.replace(known).is_some() {
                    return Err("more than one --mode".into());
                }
            }
            "--root" => roots.push(rest.next().ok_or("--root needs a node identity or page file")?.clone()),
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    let Some(package) = package else {
        if mode.is_some() || !roots.is_empty() {
            return Err("--mode and --root need --package".into());
        }
        return Ok(None);
    };
    let mode = mode.ok_or("--package needs --mode new, existing or selection")?;
    Ok(Some(Options { package, scope: context::scope(mode, roots)? }))
}

/// Why the host did not start: its exit code (09 §11 item 5) and message.
#[derive(Debug)]
pub struct Refusal {
    pub exit: u8,
    pub message: String,
}

fn usage(message: impl Into<String>) -> Refusal {
    Refusal { exit: 2, message: message.into() }
}

fn failed(message: impl Into<String>) -> Refusal {
    Refusal { exit: 1, message: message.into() }
}

/// The package folder a host opened, and what it last read or wrote there.
pub struct Package {
    /// The folder, canonical.
    root: PathBuf,
    /// The folder's files as the host last read or wrote them, verified
    /// then: they open as the host opens a folder at start.
    stored: Files,
    merge_preview: Option<merge::Preview>,
    merge_sequence: u64,
    /// The checkpoint the host last acknowledged as stored; 0 for none.
    acknowledged: usize,
    scope: WorkScope,
    methods: Methods,
}

impl Package {
    /// Reads the folder and opens `session` with the scope, before any
    /// request; `session` then offers every method but `open`. A folder
    /// that cannot be found or read itself is a usage error (09 §11 item
    /// 9); a staging folder a stopped save left beside it, an entry the
    /// host never follows, a file it cannot read and a package the session
    /// does not open are failures. A save never replaces the folder, so it
    /// may be the working directory or contain it.
    pub fn open(options: &Options, session: &mut Session) -> Result<Package, Refusal> {
        let given = options.package.display().to_string();
        let cwd = std::env::current_dir().map_err(|error| usage(format!("cannot read {given}: {error}")))?;
        // The folder's own name is never followed; its ancestors may be links.
        let path: PathBuf = cwd.join(&options.package).components().collect();
        let metadata =
            fs::symlink_metadata(&path).map_err(|error| usage(format!("cannot read {given}: {error}")))?;
        if !metadata.file_type().is_dir() {
            return Err(usage(format!("{given} is not an ordinary directory")));
        }
        let root = fs::canonicalize(&path).map_err(|error| usage(format!("cannot read {given}: {error}")))?;
        let parent = root.parent().ok_or_else(|| usage(format!("{given} has no parent directory")))?;
        // The general store keeps a saved designer project's history beside
        // its source (02 §1); only that project's Save writes it.
        if fs::symlink_metadata(parent.join("history").join("index.json")).is_ok() {
            return Err(usage(format!(
                "{given} is the source of a saved designer project; its project's Save writes it with its history"
            )));
        }
        // What a stopped save left may hold the only copy of a file; the
        // host neither deletes it nor saves beside it.
        let leftovers = folder::leftovers(parent, &root).map_err(|error| {
            failed(format!("cannot open {given}: cannot read the folder it is in: {error}"))
        })?;
        if !leftovers.is_empty() {
            let named: Vec<String> = leftovers.iter().map(|path| path.display().to_string()).collect();
            return Err(failed(format!(
                "cannot open {given}: a save that was stopped part way left {}; recover what it holds and remove it, then start again",
                named.join(", ")
            )));
        }
        let read = folder::read(&root).map_err(|error| match error {
            Unreadable::Folder(message) => usage(format!("cannot read {given}: {message}")),
            Unreadable::Entry(message) => failed(format!("cannot open {given}: {message}")),
        })?;
        open_folder(&read, Some(&options.scope), session).map_err(|unopened| match unopened {
            Unopened::Refused(response) => not_opened(&response, &given),
            unopened => failed(format!("cannot open {given}: {}", unopened.message())),
        })?;
        let methods = Methods::excluding(&["open"]).map_err(failed)?;
        session.offer(methods.clone());
        Ok(Package {
            root,
            stored: read.files,
            merge_preview: None,
            merge_sequence: 0,
            acknowledged: 0,
            scope: options.scope.clone(),
            methods,
        })
    }

    /// The scope the session was opened with.
    pub fn scope(&self) -> &WorkScope {
        &self.scope
    }

    /// The methods the session offers.
    pub fn methods(&self) -> &Methods {
        &self.methods
    }

    /// The answer to one line of `desen api`. A line whose top-level JSON
    /// object has a `host` member is the host's request, answered in the
    /// host's envelope also when the shared reader refuses it; any other
    /// line is the session's. Only a line the reader refuses is parsed
    /// twice.
    pub fn line(&mut self, session: &mut Session, bytes: &[u8]) -> String {
        match parse_request(bytes) {
            Ok(request) if request.get("host").is_some() => {
                let id = request.get("id").cloned().unwrap_or(Json::Null);
                let result = self.request(session, &request);
                response(id, session.revision(), result).to_text()
            }
            Ok(request) => session.handle(&request).to_text(),
            Err(message) if names_host(bytes) => {
                response(Json::Null, session.revision(), Err(error("invalid-request", message, Vec::new())))
                    .to_text()
            }
            Err(_) => session.handle_bytes(bytes),
        }
    }

    /// `{host:1,id?,method:"save",expected_sequence}`.
    fn request(&mut self, session: &mut Session, request: &Json) -> Result<Json, Json> {
        let Json::Object(members) = request else {
            return Err(error("invalid-request", "A host request is a JSON object.", Vec::new()));
        };
        let mut seen = BTreeSet::new();
        for (name, _) in members {
            if !seen.insert(name.as_str())
                || !matches!(
                    name.as_str(),
                    "host"
                        | "id"
                        | "method"
                        | "expected_sequence"
                        | "expected_revision"
                        | "merge_token"
                        | "resolutions"
                )
            {
                return Err(error(
                    "invalid-request",
                    format!("`{name}` is repeated or is not a field of a host request."),
                    Vec::new(),
                ));
            }
        }
        if request.get("host") != Some(&Json::Number(HOST)) {
            return Err(error("unsupported-host", "This host accepts host request version 1.", Vec::new()));
        }
        match request.get("method") {
            Some(Json::String(method)) if method == "merge-preview" => self.merge_preview(session, request),
            Some(Json::String(method)) if method == "save" && request.get("merge_token").is_some() => {
                self.save_merge(session, request)
            }
            Some(Json::String(method)) if method == "save" => {
                if request.get("expected_revision").is_some() || request.get("resolutions").is_some() {
                    Err(error("invalid-request", "A merged save needs its reviewed token.", Vec::new()))
                } else {
                    self.save(session, request.get("expected_sequence"))
                }
            }
            Some(Json::String(_)) => {
                Err(error("unsupported-method", "This host request method is not implemented.", Vec::new()))
            }
            _ => Err(error("invalid-request", "A host request needs a text `method`.", Vec::new())),
        }
    }

    /// The response to a call of the save tool with `arguments`.
    pub fn save_call(&mut self, session: &mut Session, arguments: &Json) -> Json {
        let result = (|| {
            let Json::Object(members) = arguments else {
                return Err(error("invalid-request", "desen_save takes an object.", Vec::new()));
            };
            let mut seen = BTreeSet::new();
            for (name, _) in members {
                if !seen.insert(name.as_str())
                    || !matches!(
                        name.as_str(),
                        "operation"
                            | "expected_sequence"
                            | "expected_revision"
                            | "merge_token"
                            | "resolutions"
                    )
                {
                    return Err(error(
                        "invalid-request",
                        "Unexpected or repeated save argument.",
                        Vec::new(),
                    ));
                }
            }
            match arguments.get("operation") {
                Some(Json::String(op)) if op == "merge-preview" => {
                    if arguments.get("merge_token").is_some() || arguments.get("resolutions").is_some() {
                        return Err(error(
                            "invalid-request",
                            "A merge preview takes no token or resolutions.",
                            Vec::new(),
                        ));
                    }
                    self.merge_preview(session, arguments)
                }
                None | Some(Json::String(_))
                    if arguments.get("operation").is_none()
                        || arguments.get("operation") == Some(&text("save")) =>
                {
                    if arguments.get("merge_token").is_some() {
                        self.save_merge(session, arguments)
                    } else if arguments.get("expected_revision").is_some()
                        || arguments.get("resolutions").is_some()
                    {
                        Err(error("invalid-request", "A merged save needs its reviewed token.", Vec::new()))
                    } else {
                        self.save(session, arguments.get("expected_sequence"))
                    }
                }
                _ => Err(error("invalid-request", "operation is save or merge-preview.", Vec::new())),
            }
        })();
        response(Json::Null, session.revision(), result)
    }

    /// Writes the change set at the checkpoint `expected` into the folder.
    /// The first refusal writes nothing: the arguments, the change set's
    /// own, no checkpoint, another checkpoint, then a folder that is not as
    /// the host read or wrote it. Only the files whose bytes on disk differ
    /// from the change set's end are written; when none does, nothing is,
    /// and the folder, read again, holds exactly what the host last
    /// verified. A save that writes is synced, verified against the disk
    /// as a whole and the folder opened again as at start. Once the folder
    /// holds the change set's end, the host's files become that end and
    /// the session is told so ([`Session::acknowledge`]); after any
    /// refusal or failed write neither happens.
    fn save(&mut self, session: &mut Session, expected: Option<&Json>) -> Result<Json, Json> {
        self.save_observed(session, expected, |_| {})
    }

    /// [`Package::save`], calling `before` with each changed path right
    /// before its step reads the target again.
    fn save_observed(
        &mut self,
        session: &mut Session,
        expected: Option<&Json>,
        before: impl FnMut(&str),
    ) -> Result<Json, Json> {
        self.save_judged(session, expected, before, reopened)
    }

    /// [`Package::save_observed`] whose written folder `opens` judges, as
    /// [`reopened`] does for every save.
    fn save_judged(
        &mut self,
        session: &mut Session,
        expected: Option<&Json>,
        before: impl FnMut(&str),
        opens: impl FnOnce(&Folder) -> Result<(), Json>,
    ) -> Result<Json, Json> {
        self.save_releasing(session, expected, before, opens, || {})
    }

    /// [`Package::save_judged`] that calls `releasing` right before the
    /// save releases what it staged.
    fn save_releasing(
        &mut self,
        session: &mut Session,
        expected: Option<&Json>,
        before: impl FnMut(&str),
        opens: impl FnOnce(&Folder) -> Result<(), Json>,
        releasing: impl FnMut(),
    ) -> Result<Json, Json> {
        let expected = match expected {
            Some(Json::Number(sequence))
                if *sequence >= 0.0 && sequence.fract() == 0.0 && *sequence <= 9_007_199_254_740_991.0 =>
            {
                *sequence as usize
            }
            _ => {
                return Err(error(
                    "invalid-request",
                    "`expected_sequence` is the change set's sequence: a whole number from 0.",
                    Vec::new(),
                ));
            }
        };
        let ChangeSetFiles { record, mut files, pending } = session.change_set_files()?;
        let mut derived = self.stored.clone();
        let derived_changed = desen_core::editor::requirements::refresh_files(&mut derived).map_err(|d| {
            error(
                "parse-failed",
                "Cannot calculate package requirements.",
                d.iter().map(|d| text(&d.message)).collect(),
            )
        })?;
        desen_core::editor::requirements::refresh_files(&mut files).map_err(|d| {
            error(
                "parse-failed",
                "Cannot calculate checkpoint requirements.",
                d.iter().map(|d| text(&d.message)).collect(),
            )
        })?;
        let count = |field| match record.get(field) {
            Some(Json::Number(count)) => Ok(*count),
            _ => Err(error("internal-error", format!("The change set has no `{field}`."), Vec::new())),
        };
        let (sequence, transactions) = (count("sequence")? as usize, count("transactions")?);
        if sequence == 0 && !derived_changed {
            return Err(error(
                "nothing-to-save",
                "No checkpoint has closed since the host opened the folder; there is nothing to save.",
                Vec::new(),
            ));
        }
        if sequence != expected {
            return Err(error(
                "stale-sequence",
                format!(
                    "The change set is at checkpoint {sequence}; read change-set and save the sequence you reviewed."
                ),
                Vec::new(),
            ));
        }
        let mut changes = self.changes(&record, &files)?;
        if derived_changed && !changes.iter().any(|c| c.path == "package.dsn") {
            let after = files
                .get("package.dsn")
                .cloned()
                .ok_or_else(|| error("internal-error", "Missing recalculated manifest.", Vec::new()))?;
            changes.push(Change { path: "package.dsn".to_string(), after: Some(after) });
        }
        let kept = if changes.is_empty() {
            // What the host holds was verified when it was read or written.
            self.unchanged()?;
            Vec::new()
        } else {
            let unchanged = || self.unchanged().map(drop);
            folder::save_releasing(&self.root, &self.stored, &changes, unchanged, opens, before, releasing)
                .map_err(|failure| match failure {
                    Failure::Refused(refusal) => refusal,
                    Failure::Stale { path, change, report } => error(
                        "stale-disk",
                        format!("{STALE_STEP} ({path} was {change}){report}"),
                        vec![object(vec![("path", text(&path)), ("change", text(change))])],
                    ),
                    Failure::Unopened { refusal, report } => reported(refusal, &report),
                    Failure::Failed(message) => error("write-failed", message, Vec::new()),
                })?
        };
        let stamps = changes
            .iter()
            .map(|change| {
                object(vec![
                    ("path", text(&change.path)),
                    ("before", stamp(self.stored.get(&change.path))),
                    ("after", stamp(change.after.as_ref())),
                ])
            })
            .collect();
        let written = !changes.is_empty();
        for Change { path, after } in changes {
            match after {
                Some(bytes) => self.stored.insert(path, bytes),
                None => self.stored.remove(&path),
            };
        }
        // The folder holds the change set's end: the journal may let it go.
        if sequence > self.acknowledged {
            session.acknowledge(sequence)?;
            self.acknowledged = sequence;
        }
        Ok(object(vec![
            ("sequence", Json::Number(sequence as f64)),
            ("transactions", Json::Number(transactions)),
            ("files", Json::Array(stamps)),
            ("pending", Json::Number(pending as f64)),
            ("written", Json::Bool(written)),
            ("kept", Json::Array(kept.iter().map(|path| text(path)).collect())),
        ]))
    }

    /// The files of the change set's `record` whose bytes on disk, as the
    /// host holds them, differ from its `end`: each with its end bytes, or
    /// none when the change set removes it. No other file is written.
    fn changes(&self, record: &Json, end: &BTreeMap<String, Vec<u8>>) -> Result<Vec<Change>, Json> {
        let Some(Json::Array(changed)) = record.get("files") else {
            return Err(error("internal-error", "The change set lists no files.", Vec::new()));
        };
        let mut changes = Vec::new();
        for change in changed {
            let path = match change.get("path") {
                Some(Json::String(path)) if folder::safe_path(path) => path,
                _ => return Err(error("internal-error", "The change set names an unsafe path.", Vec::new())),
            };
            let after = match (change.get("after"), end.get(path)) {
                (Some(Json::Null), _) => None,
                (Some(_), Some(bytes)) => Some(bytes.clone()),
                _ => {
                    return Err(error(
                        "internal-error",
                        format!("The change set's end has no `{path}`."),
                        Vec::new(),
                    ));
                }
            };
            if self.stored.get(path) != after.as_ref() {
                changes.push(Change { path: path.clone(), after });
            }
        }
        Ok(changes)
    }

    /// The folder, read again, when it holds exactly the files the host
    /// last read or wrote, and no entry it never follows; `stale-disk`
    /// otherwise.
    fn unchanged(&self) -> Result<Folder, Json> {
        let now = folder::read(&self.root)
            .map_err(|reason| error("stale-disk", format!("{STALE} ({})", reason.message()), Vec::new()))?;
        let changes = differences(&self.stored, &now);
        if changes.is_empty() {
            return Ok(now);
        }
        let diagnostics = changes
            .iter()
            .map(|(path, change)| object(vec![("path", text(path)), ("change", text(change))]))
            .collect();
        Err(error("stale-disk", STALE, diagnostics))
    }
}

/// Whether `bytes` are a JSON object with a top-level `host` member, read
/// as plain JSON within one request's bytes, whatever its id.
fn names_host(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_REQUEST_BYTES
        && json::parse_bytes(bytes)
            .is_ok_and(|value| matches!(value, Json::Object(_)) && value.get("host").is_some())
}

/// The `.dsn` paths of the folder that the opened document does not print,
/// and those it prints that the folder does not have.
fn layout<'a>(files: &'a Files, opened: &'a Json) -> (Vec<&'a str>, Vec<&'a str>) {
    let dsn = |path: &&str| path.ends_with(".dsn");
    let folder: BTreeSet<&str> = files.keys().map(String::as_str).filter(dsn).collect();
    let printed: BTreeSet<&str> = match opened.get("result").and_then(|result| result.get("files")) {
        Some(Json::Object(printed)) => printed.iter().map(|(path, _)| path.as_str()).filter(dsn).collect(),
        _ => BTreeSet::new(),
    };
    (folder.difference(&printed).copied().collect(), printed.difference(&folder).copied().collect())
}

fn listed(paths: &[String]) -> String {
    if paths.is_empty() { "none".to_string() } else { paths.join(", ") }
}

/// Why a folder, as read, does not open as the host opens it.
enum Unopened {
    /// An entry the host never follows, by path.
    NotRegular(String),
    /// The session's response that refused `open`.
    Refused(Json),
    /// The `.dsn` paths only in the folder, and those only in the document
    /// it opened.
    Layout(Vec<String>, Vec<String>),
}

impl Unopened {
    /// Why the folder does not open.
    fn message(&self) -> String {
        match self {
            Unopened::NotRegular(path) => format!(
                "{path} is a nonregular file, such as a symbolic link or a device, which this host never reads or writes"
            ),
            Unopened::Refused(response) => match response.get("error").and_then(|error| error.get("message"))
            {
                Some(Json::String(message)) => message.clone(),
                _ => "the session refused to open it".to_string(),
            },
            Unopened::Layout(folder_only, document_only) => format!(
                "its document prints its .dsn files at other paths than the folder holds them, so a save would write them beside the folder's (only in the folder: {}; only in the document: {})",
                listed(folder_only),
                listed(document_only)
            ),
        }
    }
}

/// Opens `folder`, as read, in `session` with `scope`, as the host opens
/// its folder at start: it refuses an entry the host never follows, a
/// package the session does not open, and a document that prints its
/// `.dsn` files at other paths than the folder holds them.
fn open_folder(folder: &Folder, scope: Option<&WorkScope>, session: &mut Session) -> Result<(), Unopened> {
    if let Some(path) = folder.not_regular.first() {
        return Err(Unopened::NotRegular(path.clone()));
    }
    let opened = session.handle(&open_request(&folder.files, scope));
    if opened.get("ok") != Some(&Json::Bool(true)) {
        return Err(Unopened::Refused(opened));
    }
    let (folder_only, document_only) = layout(&folder.files, &opened);
    if folder_only.is_empty() && document_only.is_empty() {
        return Ok(());
    }
    let owned = |paths: Vec<&str>| paths.into_iter().map(String::from).collect();
    Err(Unopened::Layout(owned(folder_only), owned(document_only)))
}

/// Refuses with `reopen-failed`, and the session's diagnostics, unless the
/// package `folder`, as a save left it and read again, opens in a session
/// of its own as the host opens its folder at start. It opens without a
/// work scope: the scope judges the work, not whether the package opens.
fn reopened(folder: &Folder) -> Result<(), Json> {
    open_folder(folder, None, &mut Session::new()).map_err(|unopened| {
        let diagnostics = match &unopened {
            Unopened::Refused(response) => {
                match response.get("error").and_then(|error| error.get("diagnostics")) {
                    Some(Json::Array(diagnostics)) => diagnostics.clone(),
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
        error("reopen-failed", format!("{REOPEN} ({})", unopened.message()), diagnostics)
    })
}

/// The `error` object `refusal` with `report` after its message.
fn reported(mut refusal: Json, report: &str) -> Json {
    if let Json::Object(fields) = &mut refusal {
        for (name, value) in fields {
            if let ("message", Json::String(message)) = (name.as_str(), value) {
                message.push_str(report);
            }
        }
    }
    refusal
}

/// The descriptor of the save tool, listed after the authoring tool.
pub fn save_descriptor() -> Json {
    let schema = object(vec![
        ("type", text("object")),
        (
            "properties",
            object(vec![
                (
                    "expected_sequence",
                    object(vec![("type", text("integer")), ("minimum", Json::Number(0.0))]),
                ),
                (
                    "operation",
                    object(vec![
                        ("type", text("string")),
                        ("enum", Json::Array(vec![text("save"), text("merge-preview")])),
                    ]),
                ),
                ("expected_revision", object(vec![("type", text("string"))])),
                ("merge_token", object(vec![("type", text("string"))])),
                (
                    "resolutions",
                    object(vec![
                        ("type", text("object")),
                        (
                            "additionalProperties",
                            object(vec![("enum", Json::Array(vec![text("ours"), text("theirs")]))]),
                        ),
                    ]),
                ),
            ]),
        ),
        ("required", Json::Array(vec![text("expected_sequence")])),
        ("additionalProperties", Json::Bool(false)),
    ]);
    object(vec![
        ("name", text(SAVE)),
        ("title", text("Save the verified change set")),
        (
            "description",
            text(
                "Writes this session's change set (what change-set answers, up to its last checkpoint) back into the package folder the host opened. Give expected_sequence, the sequence of the change set you reviewed. It writes only while the folder holds exactly what this host read or last saved, writes only the files the change set changes and never pending transactions; saving the same change set again writes nothing. To reconcile disk edits, first use operation merge-preview with expected_revision and expected_sequence, review candidate/conflicts, then save with that merge_token and explicit resolutions (ours or theirs).",
            ),
        ),
        ("inputSchema", schema),
        (
            "annotations",
            object(vec![
                ("readOnlyHint", Json::Bool(false)),
                ("destructiveHint", Json::Bool(true)),
                ("idempotentHint", Json::Bool(true)),
                ("openWorldHint", Json::Bool(false)),
            ]),
        ),
    ])
}

/// `open` of the folder's files, each read as `desen check` reads it, with
/// the work `scope` when there is one.
fn open_request(files: &Files, scope: Option<&WorkScope>) -> Json {
    let files = files
        .iter()
        .map(|(path, bytes)| {
            let content = match Content::from_bytes(path, bytes.clone()) {
                Content::Text(source) => text(&source),
                Content::File(file) => object(vec![
                    ("base64", text(&base64::encode(file.bytes()))),
                    ("mime", text(file.mime_type())),
                ]),
            };
            (path.clone(), content)
        })
        .collect();
    object(vec![
        ("api", Json::Number(1.0)),
        ("method", text("open")),
        ("files", Json::Object(files)),
        ("scope", scope.map_or(Json::Null, context::scope_json)),
    ])
}

/// The refusal of a folder the session did not open: a scope root that
/// names nothing is an argument error; any other refusal comes with its
/// diagnostics in `desen check`'s text format (09 §11 item 4).
fn not_opened(response: &Json, given: &str) -> Refusal {
    let field = |value: &Json, name: &str| match value.get(name) {
        Some(Json::String(text)) => text.clone(),
        _ => String::new(),
    };
    let refusal = response.get("error").cloned().unwrap_or(Json::Null);
    let message = field(&refusal, "message");
    if field(&refusal, "code") == "unknown-scope-target" {
        return usage(message);
    }
    let prefix = if given == "." { String::new() } else { format!("{}/", given.trim_end_matches('/')) };
    let mut lines = vec![format!("cannot open {given}: {message}")];
    if let Some(Json::Array(diagnostics)) = refusal.get("diagnostics") {
        for diagnostic in diagnostics {
            let file = field(diagnostic, "file");
            let path = if file.is_empty() {
                prefix.trim_end_matches('/').to_string()
            } else {
                prefix.clone() + &file
            };
            let place = match (diagnostic.get("line"), diagnostic.get("column")) {
                (Some(Json::Number(line)), Some(Json::Number(column))) => format!(":{line}:{column}"),
                _ => String::new(),
            };
            let severity = if field(diagnostic, "severity") == "warning" { "W" } else { "E" };
            lines.push(format!(
                "{path}{place}: {severity} {} {}",
                field(diagnostic, "code"),
                field(diagnostic, "message")
            ));
        }
    }
    failed(lines.join("\n"))
}

/// `{sha256,bytes}` of a file's bytes, or null for no file.
fn stamp(bytes: Option<&Vec<u8>>) -> Json {
    bytes.map_or(Json::Null, |bytes| {
        object(vec![("sha256", text(&to_hex(&sha256(bytes)))), ("bytes", Json::Number(bytes.len() as f64))])
    })
}

/// `{code,message,diagnostics}`, the error of a response.
fn error(code: &str, message: impl Into<String>, diagnostics: Vec<Json>) -> Json {
    object(vec![
        ("code", text(code)),
        ("message", text(&message.into())),
        ("diagnostics", Json::Array(diagnostics)),
    ])
}

/// `{host:1,id,revision,ok,result|error}`: a host request's answer, with
/// the session's revision.
fn response(id: Json, revision: Option<String>, result: Result<Json, Json>) -> Json {
    let mut fields = vec![
        ("host", Json::Number(HOST)),
        ("id", id),
        ("revision", revision.as_deref().map_or(Json::Null, text)),
    ];
    match result {
        Ok(result) => fields.extend([("ok", Json::Bool(true)), ("result", result)]),
        Err(error) => fields.extend([("ok", Json::Bool(false)), ("error", error)]),
    }
    object(fields)
}

fn text(value: &str) -> Json {
    Json::String(value.into())
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(name, value)| (name.into(), value)).collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn host_options_need_a_package_with_a_mode_and_read_the_scope_as_core_does() {
        assert_eq!(parse_args(&[]), Ok(None));
        let options = parse_args(&args(&["--root", "pages/a.dsn", "--mode", "new", "--package", "p"]));
        let scope = context::scope(ScopeMode::New, vec!["pages/a.dsn".to_string()]).unwrap();
        assert_eq!(options, Ok(Some(Options { package: PathBuf::from("p"), scope })));
        for (given, refusal) in [
            (&["--package"][..], "--package needs a folder"),
            (&["--package", "a", "--package", "b"], "more than one package folder"),
            (&["--package", "a"], "--package needs --mode"),
            (&["--package", "a", "--mode"], "--mode needs"),
            (&["--package", "a", "--mode", "new", "--mode", "new"], "more than one --mode"),
            (&["--package", "a", "--mode", "all"], "unknown mode `all`"),
            (&["--package", "a", "--mode", "new", "--root"], "--root needs"),
            (&["--mode", "new"], "need --package"),
            (&["--root", "pages/a.dsn"], "need --package"),
            (&["--port", "8000"], "unexpected argument `--port`"),
            (&["--package", "a", "--mode", "selection"], "needs at least one root"),
            (&["--package", "a", "--mode", "new", "--root", "x", "--root", "x"], "distinct"),
        ] {
            let error = parse_args(&args(given)).unwrap_err();
            assert!(error.contains(refusal), "{given:?}: {error}");
        }
    }

    #[test]
    fn folder_differences_name_each_changed_path_in_order() {
        let files = |items: &[(&str, &[u8])]| -> Files {
            items.iter().map(|(path, bytes)| (path.to_string(), bytes.to_vec())).collect()
        };
        let before = files(&[("a.dsn", b"a"), ("b.dsn", b"b"), ("c.dsn", b"c"), ("e.dsn", b"e")]);
        let now = Folder {
            files: files(&[("a.dsn", b"a"), ("b.dsn", b"B"), ("d.dsn", b"d")]),
            not_regular: vec!["e.dsn".to_string(), "f".to_string()],
        };
        let found = differences(&before, &now);
        let found: Vec<(&str, &str)> = found.iter().map(|(path, change)| (path.as_str(), *change)).collect();
        assert_eq!(
            found,
            [
                ("b.dsn", "changed"),
                ("c.dsn", "removed"),
                ("d.dsn", "added"),
                ("e.dsn", "changed"),
                ("f", "added")
            ]
        );
        assert_eq!(stamp(None), Json::Null);
        assert_eq!(stamp(Some(&b"B".to_vec())).get("sha256"), Some(&text(&to_hex(&sha256(b"B")))));
    }

    #[test]
    fn a_host_line_is_one_with_a_top_level_host_member_whatever_its_id() {
        assert!(names_host(br#"{"host":1,"id":1.5}"#));
        assert!(names_host(br#"{"id":9007199254740993,"host":"x"}"#));
        for line in
            [&br#"{"api":1,"id":1.5}"#[..], br#"[{"host":1}]"#, br#"{"id":{"host":1}}"#, b"{", b"\xff"]
        {
            assert!(!names_host(line), "{}", String::from_utf8_lossy(line));
        }
    }

    #[test]
    fn the_layout_names_dsn_paths_the_document_prints_elsewhere() {
        let files: Files = [("screens/home.dsn", "thing home\n"), ("package.dsn", ""), ("assets/a.png", "")]
            .into_iter()
            .map(|(path, bytes)| (path.to_string(), bytes.as_bytes().to_vec()))
            .collect();
        let printed = object(vec![("package.dsn", text("")), ("pages/home.dsn", text(""))]);
        let opened = object(vec![("result", object(vec![("files", printed)]))]);
        assert_eq!(layout(&files, &opened), (vec!["screens/home.dsn"], vec!["pages/home.dsn"]));
    }

    static NEXT_SCRATCH: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// A parent folder of its own under the temporary directory with an
    /// empty package folder `pkg/pages/` in it; dropping it removes that
    /// parent folder only.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let next = NEXT_SCRATCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let parent =
                std::env::temp_dir().join(format!("desen-host-{name}-{}-{next}", std::process::id()));
            fs::create_dir(&parent).unwrap();
            let scratch = Scratch(parent);
            fs::create_dir_all(scratch.0.join("pkg/pages")).unwrap();
            scratch
        }

        /// The package folder, canonical, as the host holds it.
        fn root(&self) -> PathBuf {
            fs::canonicalize(self.0.join("pkg")).unwrap()
        }

        /// The entries beside the package folder, such as a staging folder
        /// a save left.
        fn beside(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name != "pkg")
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn held(items: &[(&str, &str)]) -> Files {
        items.iter().map(|(path, bytes)| (path.to_string(), bytes.as_bytes().to_vec())).collect()
    }

    fn change(path: &str, after: Option<&str>) -> folder::Change {
        folder::Change { path: path.to_string(), after: after.map(|bytes| bytes.as_bytes().to_vec()) }
    }

    /// Another editor saves a file the change set replaces after the save's
    /// last check of the folder: its bytes stay, and nothing is written.
    #[test]
    fn a_save_never_replaces_a_file_changed_after_its_last_check() {
        let scratch = Scratch::new("replace");
        let root = scratch.root();
        let home = root.join("pages/home.dsn");
        fs::write(&home, "old").unwrap();
        let changes = [change("pages/home.dsn", Some("new")), change("pages/next.dsn", Some("next"))];
        let written = folder::write(&root, &held(&[("pages/home.dsn", "old")]), &changes, || {
            fs::write(&home, "external").map_err(|_| ())
        });
        assert_eq!(fs::read(&home).unwrap(), b"external");
        assert!(written.is_err());
        assert!(!root.join("pages/next.dsn").exists());
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// Another editor creates a file the change set adds after the save's
    /// last check: the new file stays, and nothing is written.
    #[test]
    fn a_save_never_overwrites_a_file_added_after_its_last_check() {
        let scratch = Scratch::new("add");
        let root = scratch.root();
        let added = root.join("pages/added.dsn");
        let changes = [change("pages/added.dsn", Some("new"))];
        let written =
            folder::write(&root, &held(&[]), &changes, || fs::write(&added, "external").map_err(|_| ()));
        assert_eq!(fs::read(&added).unwrap(), b"external");
        assert!(written.is_err());
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// Another editor changes a file the change set removes after the
    /// save's last check: the file stays with its new bytes.
    #[test]
    fn a_save_never_removes_a_file_changed_after_its_last_check() {
        let scratch = Scratch::new("remove");
        let root = scratch.root();
        let old = root.join("pages/old.dsn");
        fs::write(&old, "old").unwrap();
        let changes = [change("pages/old.dsn", None)];
        let written = folder::write(&root, &held(&[("pages/old.dsn", "old")]), &changes, || {
            fs::write(&old, "external").map_err(|_| ())
        });
        assert_eq!(fs::read(&old).ok(), Some(b"external".to_vec()));
        assert!(written.is_err());
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// A step that finds its target changed is refused as stale, naming the
    /// path, and the steps before it are put back: here a file appears where
    /// the save adds one, after it moved out the file it removes.
    #[test]
    fn a_stale_step_names_its_path_and_puts_back_the_steps_before_it() {
        let scratch = Scratch::new("stale-step");
        let root = scratch.root();
        fs::write(root.join("pages/old.dsn"), "old").unwrap();
        let changes = [change("pages/new.dsn", Some("new")), change("pages/old.dsn", None)];
        let held = held(&[("pages/old.dsn", "old")]);
        let written = folder::write_observed(
            &root,
            &held,
            &changes,
            || Ok::<(), ()>(()),
            |path| {
                if path == "pages/new.dsn" {
                    fs::write(root.join("pages/new.dsn"), "external").unwrap();
                }
            },
        );
        let Err(folder::Failure::Stale { path, change, report }) = written else {
            panic!("the save was not refused as stale")
        };
        assert_eq!((path.as_str(), change), ("pages/new.dsn", "added"));
        assert!(
            report.contains("restored pages/old.dsn") && report.contains("the package is as it was"),
            "{report}"
        );
        assert_eq!(fs::read(root.join("pages/old.dsn")).unwrap(), b"old");
        assert_eq!(fs::read(root.join("pages/new.dsn")).unwrap(), b"external");
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// Another editor changes a file after the save wrote it, and a later
    /// step fails: putting back the steps leaves that file as the editor
    /// made it, and the original stays in the staging folder, named.
    #[test]
    fn a_failed_save_leaves_a_file_changed_after_it_wrote_it_and_keeps_the_original() {
        let scratch = Scratch::new("after-write");
        let root = scratch.root();
        let page = root.join("pages/a.dsn");
        fs::write(&page, "old").unwrap();
        let changes = [change("pages/a.dsn", Some("new")), change("fresh/b.dsn", Some("b"))];
        let held = held(&[("pages/a.dsn", "old")]);
        let written = folder::write_observed(
            &root,
            &held,
            &changes,
            || Ok::<(), ()>(()),
            |path| {
                if path == "fresh/b.dsn" {
                    assert_eq!(fs::read(&page).unwrap(), b"new");
                    fs::write(&page, "external").unwrap();
                    // A file where the next step needs a directory fails it.
                    fs::write(root.join("fresh"), "file").unwrap();
                }
            },
        );
        let Err(folder::Failure::Failed(message)) = written else { panic!("the save did not fail") };
        assert_eq!(fs::read(&page).unwrap(), b"external");
        assert_eq!(fs::read(root.join("fresh")).unwrap(), b"file");
        assert!(message.contains("cannot write fresh/b.dsn"), "{message}");
        assert!(message.contains("left pages/a.dsn as it is"), "{message}");
        let beside = scratch.beside();
        let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
        let staging = fs::canonicalize(scratch.0.join(staging)).unwrap();
        let kept: Vec<PathBuf> = fs::read_dir(&staging).unwrap().map(|entry| entry.unwrap().path()).collect();
        let [original] = kept.as_slice() else { panic!("one kept file: {kept:?}") };
        assert_eq!(fs::read(original).unwrap(), b"old");
        assert!(message.contains(&original.display().to_string()), "{message}");
    }

    /// Another editor changes a file the save wrote before its last step,
    /// and that step succeeds: the final files never all held, so the save
    /// is refused as stale, naming the file. It keeps the editor's bytes,
    /// puts back the step that is still the save's own, and keeps the
    /// original it replaced in the staging folder, named.
    #[test]
    fn a_save_refuses_when_a_file_it_wrote_changed_before_its_last_step() {
        let scratch = Scratch::new("final-set");
        let root = scratch.root();
        let (a, b) = (root.join("pages/a.dsn"), root.join("pages/b.dsn"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let held = held(&[("pages/a.dsn", "a"), ("pages/b.dsn", "b")]);
        let changes = [change("pages/a.dsn", Some("A")), change("pages/b.dsn", Some("B"))];
        let written = folder::write_observed(
            &root,
            &held,
            &changes,
            || Ok::<(), ()>(()),
            |path| {
                if path == "pages/b.dsn" {
                    assert_eq!(fs::read(&a).unwrap(), b"A");
                    fs::write(&a, "external").unwrap();
                }
            },
        );
        let Err(folder::Failure::Stale { path, change, report }) = written else {
            panic!("the save was not refused as stale")
        };
        assert_eq!((path.as_str(), change), ("pages/a.dsn", "changed"));
        assert_eq!(fs::read(&a).unwrap(), b"external");
        assert_eq!(fs::read(&b).unwrap(), b"b");
        assert!(report.contains("restored pages/b.dsn"), "{report}");
        assert!(report.contains("left pages/a.dsn as it is"), "{report}");
        let beside = scratch.beside();
        let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
        let staging = fs::canonicalize(scratch.0.join(staging)).unwrap();
        let kept: Vec<PathBuf> = fs::read_dir(&staging).unwrap().map(|entry| entry.unwrap().path()).collect();
        let [original] = kept.as_slice() else { panic!("one kept file: {kept:?}") };
        assert_eq!(fs::read(original).unwrap(), b"a");
        assert!(report.contains(&original.display().to_string()), "{report}");
    }

    /// The host judges the folder after the last step, as written, before
    /// any original is released; its refusal puts back every step that is
    /// still the save's own, and the package is as it was.
    #[test]
    fn a_save_the_host_refuses_after_its_last_step_puts_back_what_it_wrote() {
        let scratch = Scratch::new("unopened");
        let root = scratch.root();
        fs::write(root.join("pages/a.dsn"), "a").unwrap();
        let held = held(&[("pages/a.dsn", "a")]);
        let changes = [change("pages/a.dsn", Some("A")), change("pages/b.dsn", Some("B"))];
        let mut judged = None;
        let written = folder::save(
            &root,
            &held,
            &changes,
            || Ok(()),
            |now: &Folder| {
                judged = Some(now.files.clone());
                Err("refused")
            },
            |_| {},
        );
        let Err(folder::Failure::Unopened { refusal, report }) = written else {
            panic!("the host's refusal did not stop the save")
        };
        assert_eq!(refusal, "refused");
        assert_eq!(judged, Some(self::held(&[("pages/a.dsn", "A"), ("pages/b.dsn", "B")])));
        assert!(report.contains("restored pages/a.dsn"), "{report}");
        assert!(report.contains("removed the new pages/b.dsn"), "{report}");
        assert!(report.contains("the package is as it was"), "{report}");
        assert_eq!(fs::read(root.join("pages/a.dsn")).unwrap(), b"a");
        assert!(!root.join("pages/b.dsn").exists());
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// Before it acknowledges, the host opens the saved folder again as it
    /// opens one at start, in a session of its own and without a work
    /// scope: a file past its size limit, an entry it never follows and a
    /// file its document prints elsewhere each refuse with `reopen-failed`.
    #[test]
    fn the_saved_folder_is_opened_again_as_the_host_opens_one_at_start() {
        let manifest = "desen 1\n\npackage acme/host\n  version: \"0.0.0\"\n  engine: \"1.0\"\n";
        let folder = |files: &[(&str, &str)], not_regular: &[&str]| Folder {
            files: held(files),
            not_regular: not_regular.iter().map(|path| path.to_string()).collect(),
        };
        assert_eq!(reopened(&folder(&[("package.dsn", manifest)], &[])), Ok(()));
        let oversized =
            format!("page home\n\nthing home\n  content.text.value: \"{}\"\n", "x".repeat(1 << 20));
        let refused =
            reopened(&folder(&[("package.dsn", manifest), ("pages/home.dsn", oversized.as_str())], &[]));
        let refused = refused.unwrap_err();
        assert_eq!(refused.get("code"), Some(&text("reopen-failed")));
        let Some(Json::Array(diagnostics)) = refused.get("diagnostics") else {
            panic!("{}", refused.to_text())
        };
        let codes: Vec<Option<&Json>> = diagnostics.iter().map(|diagnostic| diagnostic.get("code")).collect();
        assert_eq!(codes, [Some(&text("D6008"))]);
        for (files, not_regular, reason) in [
            (
                &[("package.dsn", manifest)][..],
                &["pages/link.dsn"][..],
                "pages/link.dsn is a nonregular file",
            ),
            (
                &[("package.dsn", manifest), ("screens/home.dsn", "thing home\n")][..],
                &[][..],
                "only in the folder: screens/home.dsn",
            ),
        ] {
            let refused = reopened(&folder(files, not_regular)).unwrap_err();
            assert_eq!(refused.get("code"), Some(&text("reopen-failed")), "{}", refused.to_text());
            assert!(refused.to_text().contains(reason), "{}", refused.to_text());
        }
        let message = |error: &Json| error.get("message").cloned();
        assert_eq!(
            message(&reported(error("x", "Stopped", Vec::new()), "; restored a")),
            Some(text("Stopped; restored a"))
        );
    }

    /// A package folder in a scratch parent, with `package.dsn` and the
    /// pages `a` and `b`, opened by a host in `session` with the existing
    /// scope.
    fn opened_package(scratch: &Scratch, session: &mut Session) -> Package {
        let root = scratch.root();
        let manifest = "desen 1\n\npackage acme/host\n  version: \"0.0.0\"\n  engine: \"1.0\"\n";
        fs::write(root.join("package.dsn"), manifest).unwrap();
        for name in ["a", "b"] {
            let page = format!(
                "page {name}\n\nthing note\n  geometry.size.width: 100\n  geometry.size.height: 100\n  content.text.value: \"Original\"\n"
            );
            fs::write(root.join(format!("pages/{name}.dsn")), page).unwrap();
        }
        let scope = context::scope(ScopeMode::Existing, Vec::new()).unwrap();
        Package::open(&Options { package: root, scope }, session).unwrap()
    }

    /// A file the save wrote changes before its last step, which succeeds:
    /// the save is refused as stale, the editor's bytes stay, the host
    /// keeps the files it held and acknowledges nothing. Once the disk is
    /// as the host held it, a later save writes the change set and
    /// acknowledges it.
    #[test]
    fn a_save_whose_final_files_never_all_held_acknowledges_nothing() {
        let scratch = Scratch::new("acknowledge");
        let mut session = Session::new();
        let mut package = opened_package(&scratch, &mut session);
        let root = scratch.root();
        let (a, b) = (root.join("pages/a.dsn"), root.join("pages/b.dsn"));
        let (held_a, held_b) = (fs::read(&a).unwrap(), fs::read(&b).unwrap());
        let set = |page: &str| {
            object(vec![
                ("op", text("set")),
                ("target", text(&format!("pages/{page}.dsn#note@content.text.value"))),
                ("value", text("Changed")),
            ])
        };
        let apply = object(vec![
            ("api", Json::Number(1.0)),
            ("id", text("apply")),
            ("method", text("apply")),
            ("expected_revision", text("1")),
            ("commands", Json::Array(vec![set("a"), set("b")])),
        ]);
        let applied = session.handle(&apply);
        assert_eq!(applied.get("ok"), Some(&Json::Bool(true)), "{}", applied.to_text());
        let end = session.change_set_files().unwrap().files;
        let acknowledged = |session: &mut Session| {
            let changes = object(vec![
                ("api", Json::Number(1.0)),
                ("id", text("changes")),
                ("method", text("changes")),
            ]);
            session.handle(&changes).get("result").and_then(|result| result.get("acknowledged")).cloned()
        };

        let refused = package
            .save_observed(&mut session, Some(&Json::Number(1.0)), |path| {
                if path == "pages/b.dsn" {
                    fs::write(&a, "external").unwrap();
                }
            })
            .unwrap_err();
        assert_eq!(refused.get("code"), Some(&text("stale-disk")), "{}", refused.to_text());
        let named =
            Json::Array(vec![object(vec![("path", text("pages/a.dsn")), ("change", text("changed"))])]);
        assert_eq!(refused.get("diagnostics"), Some(&named));
        assert_eq!(fs::read(&a).unwrap(), b"external");
        assert_eq!(fs::read(&b).unwrap(), held_b);
        assert_eq!(package.stored.get("pages/a.dsn"), Some(&held_a));
        assert_eq!(package.stored.get("pages/b.dsn"), Some(&held_b));
        assert_eq!(package.acknowledged, 0);
        assert_eq!(acknowledged(&mut session), Some(Json::Number(0.0)));
        // The original the save replaced stays beside the package, named.
        let beside = scratch.beside();
        let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
        let staging = fs::canonicalize(scratch.0.join(staging)).unwrap();
        let kept: Vec<PathBuf> = fs::read_dir(&staging).unwrap().map(|entry| entry.unwrap().path()).collect();
        let [original] = kept.as_slice() else { panic!("one kept file: {kept:?}") };
        assert_eq!(fs::read(original).unwrap(), held_a);
        assert!(refused.to_text().contains(&original.display().to_string()), "{}", refused.to_text());

        fs::write(&a, &held_a).unwrap();
        let saved = package.save(&mut session, Some(&Json::Number(1.0))).unwrap();
        assert_eq!(saved.get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
        assert_eq!(fs::read(&a).unwrap(), end["pages/a.dsn"]);
        assert_eq!(fs::read(&b).unwrap(), end["pages/b.dsn"]);
        assert_eq!(package.stored.get("pages/a.dsn"), Some(&end["pages/a.dsn"]));
        assert_eq!(package.acknowledged, 1);
        assert_eq!(acknowledged(&mut session), Some(Json::Number(1.0)));
    }

    /// The permission bits of `path`.
    #[cfg(unix)]
    fn mode(path: &std::path::Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
    }

    /// Another editor writes a file the save moved out, through a
    /// descriptor it opened before the save: the moved original no longer
    /// has the bytes the host holds. Judged before any original is
    /// released, that is external content: the save is refused as stale,
    /// naming the path, and its steps are put back, so the editor's bytes
    /// are at their path again and nothing stays beside the package.
    #[cfg(unix)]
    #[test]
    fn a_save_refuses_when_an_original_it_moved_out_changed_in_place() {
        use std::os::unix::fs::FileExt;
        let scratch = Scratch::new("in-place");
        let root = scratch.root();
        let (a, b) = (root.join("pages/a.dsn"), root.join("pages/b.dsn"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let editor = fs::OpenOptions::new().write(true).open(&a).unwrap();
        let held = held(&[("pages/a.dsn", "a"), ("pages/b.dsn", "b")]);
        let changes = [change("pages/a.dsn", Some("A")), change("pages/b.dsn", Some("B"))];
        let written = folder::write_observed(
            &root,
            &held,
            &changes,
            || Ok::<(), ()>(()),
            |path| {
                if path == "pages/b.dsn" {
                    assert_eq!(fs::read(&a).unwrap(), b"A");
                    editor.write_all_at(b"X", 0).unwrap();
                }
            },
        );
        assert!(written.is_err(), "the save completed and kept {:?}", written.ok());
        let Err(folder::Failure::Stale { path, change, report }) = written else {
            panic!("the save was not refused as stale")
        };
        assert_eq!((path.as_str(), change), ("pages/a.dsn", "changed"));
        assert_eq!(fs::read(&a).unwrap(), b"X");
        assert_eq!(fs::read(&b).unwrap(), b"b");
        assert!(report.contains("restored") && report.contains("pages/a.dsn"), "{report}");
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// The host acknowledges nothing when an original the save moved out
    /// changed in place: its files stay those it held, the session's
    /// journal keeps its base, and the editor's bytes are at their path.
    #[cfg(unix)]
    #[test]
    fn a_save_whose_moved_original_changed_in_place_acknowledges_nothing() {
        use std::os::unix::fs::FileExt;
        let scratch = Scratch::new("in-place-host");
        let mut session = Session::new();
        let mut package = opened_package(&scratch, &mut session);
        let root = scratch.root();
        let a = root.join("pages/a.dsn");
        let held_a = fs::read(&a).unwrap();
        let set = |page: &str| {
            object(vec![
                ("op", text("set")),
                ("target", text(&format!("pages/{page}.dsn#note@content.text.value"))),
                ("value", text("Changed")),
            ])
        };
        let apply = object(vec![
            ("api", Json::Number(1.0)),
            ("method", text("apply")),
            ("expected_revision", text("1")),
            ("commands", Json::Array(vec![set("a"), set("b")])),
        ]);
        let applied = session.handle(&apply);
        assert_eq!(applied.get("ok"), Some(&Json::Bool(true)), "{}", applied.to_text());
        let editor = fs::OpenOptions::new().write(true).open(&a).unwrap();
        let external = vec![b'X'; held_a.len()];
        let saved = package.save_observed(&mut session, Some(&Json::Number(1.0)), |path| {
            if path == "pages/b.dsn" {
                editor.write_all_at(&external, 0).unwrap();
            }
        });
        assert!(
            saved.is_err(),
            "the save completed: {}",
            saved.as_ref().map_or(String::new(), Json::to_text)
        );
        let refused = saved.unwrap_err();
        assert_eq!(refused.get("code"), Some(&text("stale-disk")), "{}", refused.to_text());
        assert_eq!(fs::read(&a).unwrap(), external);
        assert_eq!(package.stored.get("pages/a.dsn"), Some(&held_a));
        assert_eq!(package.acknowledged, 0);
        let changes =
            object(vec![("api", Json::Number(1.0)), ("id", text("changes")), ("method", text("changes"))]);
        let journal = session.handle(&changes);
        assert_eq!(
            journal.get("result").and_then(|result| result.get("acknowledged")),
            Some(&Json::Number(0.0))
        );
    }

    /// The staging directory and the files staged in it are the owner's own
    /// until a file is placed: the directory is 0700, each staged file
    /// 0600. A placed file then has the permission bits of the file it
    /// replaces, an added one those a new file gets.
    #[cfg(unix)]
    #[test]
    fn a_save_stages_privately_and_places_each_file_with_its_own_bits() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("private");
        let root = scratch.root();
        let a = root.join("pages/a.dsn");
        fs::write(&a, "a").unwrap();
        fs::set_permissions(&a, fs::Permissions::from_mode(0o640)).unwrap();
        let fresh = scratch.0.join("fresh");
        fs::write(&fresh, "").unwrap();
        let default = mode(&fresh);
        fs::remove_file(&fresh).unwrap();
        let held = held(&[("pages/a.dsn", "a")]);
        let changes = [change("pages/a.dsn", Some("A")), change("pages/b.dsn", Some("B"))];
        let mut staged = Vec::new();
        let written = folder::write_observed(
            &root,
            &held,
            &changes,
            || Ok::<(), ()>(()),
            |_| {
                let beside = scratch.beside();
                let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
                let staging = scratch.0.join(staging);
                let files: Vec<u32> =
                    fs::read_dir(&staging).unwrap().map(|entry| mode(&entry.unwrap().path())).collect();
                staged.push((mode(&staging), files));
            },
        );
        assert!(written.is_ok(), "the save did not complete");
        for (directory, _) in &staged {
            assert_eq!(*directory, 0o700, "{staged:?}");
        }
        assert_eq!(staged.len(), 2);
        // Before the first step every file there is staged, none placed.
        let (_, first) = &staged[0];
        assert!(!first.is_empty() && first.iter().all(|file| *file == 0o600), "{staged:?}");
        assert_eq!(mode(&a), 0o640);
        assert_eq!(mode(&root.join("pages/b.dsn")), default);
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// A save whose folder cannot be read again after its last step fails:
    /// it puts back every step and names them, and nothing stays beside the
    /// package.
    #[test]
    fn a_save_that_cannot_read_the_folder_again_puts_back_its_steps() {
        let scratch = Scratch::new("reread");
        let root = scratch.root();
        fs::write(root.join("pages/a.dsn"), "a").unwrap();
        let held = held(&[("pages/a.dsn", "a")]);
        let changes = [change("pages/a.dsn", Some("A")), change("pages/b.dsn", Some("B"))];
        let written = folder::write_rereading::<()>(
            &root,
            &held,
            &changes,
            |_| {},
            |_| Err(folder::Unreadable::Folder("it went away".to_string())),
        );
        let Err(folder::Failure::Failed(message)) = written else { panic!("the save did not fail") };
        assert!(message.contains("cannot read the package folder again: it went away"), "{message}");
        assert!(message.contains("restored pages/a.dsn"), "{message}");
        assert!(message.contains("removed the new pages/b.dsn"), "{message}");
        assert!(message.contains("the package is as it was"), "{message}");
        assert_eq!(fs::read(root.join("pages/a.dsn")).unwrap(), b"a");
        assert!(!root.join("pages/b.dsn").exists());
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// `apply` of `commands` to `session`'s first revision.
    fn apply_first(session: &mut Session, commands: Vec<Json>) {
        apply_at(session, "1", commands);
    }

    /// A `set` of the note's text on the page `name`.
    fn note(name: &str, value: &str) -> Json {
        object(vec![
            ("op", text("set")),
            ("target", text(&format!("pages/{name}.dsn#note@content.text.value"))),
            ("value", text(value)),
        ])
    }

    /// The `acknowledged` of the session's `changes`.
    fn journal_acknowledged(session: &mut Session) -> Option<Json> {
        let changes =
            object(vec![("api", Json::Number(1.0)), ("id", text("changes")), ("method", text("changes"))]);
        session.handle(&changes).get("result").and_then(|result| result.get("acknowledged")).cloned()
    }

    /// The host refuses a written folder that does not open again with
    /// `reopen-failed`, through the judgment every save passes: the save
    /// puts back its steps, the host keeps the files it held and
    /// acknowledges nothing. The next save writes and acknowledges.
    #[test]
    fn a_written_folder_that_does_not_open_again_is_refused_and_acknowledges_nothing() {
        let scratch = Scratch::new("reopen");
        let mut session = Session::new();
        let mut package = opened_package(&scratch, &mut session);
        let root = scratch.root();
        let held_a = fs::read(root.join("pages/a.dsn")).unwrap();
        apply_first(&mut session, vec![note("a", "Changed")]);
        // The folder as written, with an entry the host never follows.
        let refused = package
            .save_judged(
                &mut session,
                Some(&Json::Number(1.0)),
                |_| {},
                |written| {
                    let link = Folder {
                        files: written.files.clone(),
                        not_regular: vec!["pages/link.dsn".to_string()],
                    };
                    reopened(&link)
                },
            )
            .unwrap_err();
        assert_eq!(refused.get("code"), Some(&text("reopen-failed")), "{}", refused.to_text());
        let message = refused.get("message").map(Json::to_text).unwrap_or_default();
        assert!(message.contains("pages/link.dsn") && message.contains("restored pages/a.dsn"), "{message}");
        assert_eq!(fs::read(root.join("pages/a.dsn")).unwrap(), held_a);
        assert_eq!(package.stored.get("pages/a.dsn"), Some(&held_a));
        assert_eq!(package.acknowledged, 0);
        assert_eq!(journal_acknowledged(&mut session), Some(Json::Number(0.0)));
        let saved = package.save(&mut session, Some(&Json::Number(1.0))).unwrap();
        assert_eq!(saved.get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
        assert_eq!(package.acknowledged, 1);
    }

    /// A step that fails, here because a file stands where the step needs a
    /// directory, fails the save with `write-failed`: the steps before it
    /// are put back, the host keeps the files it held and acknowledges
    /// nothing. Once the file is gone the same save writes everything and
    /// acknowledges it.
    #[test]
    fn a_save_whose_step_fails_acknowledges_nothing_and_a_retry_writes() {
        let scratch = Scratch::new("step-fails");
        let mut session = Session::new();
        let mut package = opened_package(&scratch, &mut session);
        let root = scratch.root();
        let held_a = fs::read(root.join("pages/a.dsn")).unwrap();
        let card = object(vec![("op", text("create")), ("kind", text("template")), ("name", text("card"))]);
        apply_first(&mut session, vec![note("a", "Changed"), card]);
        let obstruction = root.join("templates");
        let failed = package
            .save_observed(&mut session, Some(&Json::Number(1.0)), |path| {
                if path == "templates/card.dsn" {
                    fs::write(&obstruction, "file").unwrap();
                }
            })
            .unwrap_err();
        assert_eq!(failed.get("code"), Some(&text("write-failed")), "{}", failed.to_text());
        let message = failed.get("message").map(Json::to_text).unwrap_or_default();
        assert!(
            message.contains("templates/card.dsn") && message.contains("restored pages/a.dsn"),
            "{message}"
        );
        assert_eq!(fs::read(root.join("pages/a.dsn")).unwrap(), held_a);
        assert_eq!(package.stored.get("pages/a.dsn"), Some(&held_a));
        assert!(!package.stored.contains_key("templates/card.dsn"));
        assert_eq!(package.acknowledged, 0);
        assert_eq!(journal_acknowledged(&mut session), Some(Json::Number(0.0)));
        assert_eq!(scratch.beside(), Vec::<String>::new());

        fs::remove_file(&obstruction).unwrap();
        let saved = package.save(&mut session, Some(&Json::Number(1.0))).unwrap();
        assert_eq!(saved.get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
        assert!(fs::read_to_string(root.join("templates/card.dsn")).unwrap().starts_with("thing card\n"));
        assert_eq!(package.acknowledged, 1);
        assert_eq!(journal_acknowledged(&mut session), Some(Json::Number(1.0)));
    }

    /// A completed save names what its staging folder kept: here a file
    /// another program left there, so the folder stays beside the package,
    /// named in `kept`. A normal save keeps nothing.
    #[test]
    fn a_completed_save_names_what_its_staging_folder_kept() {
        let scratch = Scratch::new("kept");
        let mut session = Session::new();
        let mut package = opened_package(&scratch, &mut session);
        apply_first(&mut session, vec![note("a", "Changed"), note("b", "Changed")]);
        let saved = package
            .save_observed(&mut session, Some(&Json::Number(1.0)), |path| {
                if path == "pages/b.dsn" {
                    let beside = scratch.beside();
                    let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
                    fs::write(scratch.0.join(staging).join("stray"), "stray").unwrap();
                }
            })
            .unwrap();
        assert_eq!(saved.get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
        let beside = scratch.beside();
        let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
        let staging = fs::canonicalize(scratch.0.join(staging)).unwrap();
        assert_eq!(saved.get("kept"), Some(&Json::Array(vec![text(&staging.display().to_string())])));
        assert_eq!(fs::read(staging.join("stray")).unwrap(), b"stray");
        assert_eq!(package.acknowledged, 1);

        fs::remove_dir_all(&staging).unwrap();
        apply_at(&mut session, "2", vec![note("a", "Again")]);
        let saved = package.save(&mut session, Some(&Json::Number(2.0))).unwrap();
        assert_eq!(saved.get("kept"), Some(&Json::Array(Vec::new())), "{}", saved.to_text());
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// `apply` of `commands` to `session`'s `revision`.
    fn apply_at(session: &mut Session, revision: &str, commands: Vec<Json>) {
        let apply = object(vec![
            ("api", Json::Number(1.0)),
            ("method", text("apply")),
            ("expected_revision", text(revision)),
            ("commands", Json::Array(commands)),
        ]);
        let applied = session.handle(&apply);
        assert_eq!(applied.get("ok"), Some(&Json::Bool(true)), "{}", applied.to_text());
    }

    /// A page renamed in letter case only is removed at its old name and
    /// added at its new one; on a volume that does not tell the two names
    /// apart they are one entry. Removals come first, so the save loses
    /// nothing: the folder holds the page at its new name, with the end
    /// bytes, and the host holds that.
    #[test]
    fn a_save_writes_a_page_renamed_in_letter_case_only_without_loss() {
        let scratch = Scratch::new("case");
        let mut session = Session::new();
        let mut package = opened_package(&scratch, &mut session);
        let root = scratch.root();
        let rename =
            object(vec![("op", text("rename")), ("target", text("pages/a.dsn")), ("name", text("A"))]);
        apply_first(&mut session, vec![rename]);
        let end = session.change_set_files().unwrap().files;
        let saved = package.save(&mut session, Some(&Json::Number(1.0))).unwrap();
        assert_eq!(saved.get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
        let mut names: Vec<String> = fs::read_dir(root.join("pages"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["A.dsn", "b.dsn"]);
        assert_eq!(fs::read(root.join("pages/A.dsn")).unwrap(), end["pages/A.dsn"]);
        assert_eq!(package.stored.get("pages/A.dsn"), Some(&end["pages/A.dsn"]));
        assert!(!package.stored.contains_key("pages/a.dsn"));
        assert_eq!(package.acknowledged, 1);
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// A save with nothing to write does not open the folder again: what
    /// the host holds was verified when it wrote it, and the folder, read
    /// again, still holds exactly that. Here the judgment would refuse, and
    /// the save still answers.
    #[test]
    fn a_save_with_nothing_to_write_does_not_open_the_folder_again() {
        let scratch = Scratch::new("nothing");
        let mut session = Session::new();
        let mut package = opened_package(&scratch, &mut session);
        apply_first(&mut session, vec![note("a", "Changed")]);
        let saved = package.save(&mut session, Some(&Json::Number(1.0))).unwrap();
        assert_eq!(saved.get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
        let again = package
            .save_judged(
                &mut session,
                Some(&Json::Number(1.0)),
                |_| {},
                |_| Err(error("reopen-failed", "judged again", Vec::new())),
            )
            .unwrap();
        assert_eq!(again.get("written"), Some(&Json::Bool(false)), "{}", again.to_text());
        assert_eq!(package.acknowledged, 1);
    }

    /// The names in the staging folder beside the package, each with the
    /// inode it names.
    #[cfg(unix)]
    fn staged_inodes(scratch: &Scratch) -> Vec<(String, u64)> {
        use std::os::unix::fs::MetadataExt;
        let beside = scratch.beside();
        let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
        let mut names: Vec<(String, u64)> = fs::read_dir(scratch.0.join(staging))
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (entry.file_name().to_string_lossy().into_owned(), entry.metadata().unwrap().ino())
            })
            .collect();
        names.sort();
        names
    }

    /// A replace exchanges the names of the staged file and the file it
    /// replaces in one step, so its path never lacks a whole file: right
    /// after the step the path holds the file staged for it, under that one
    /// name, and the original holds the staged file's former name.
    #[cfg(unix)]
    #[test]
    fn a_save_replaces_a_file_by_exchanging_it_with_its_staged_file() {
        use std::os::unix::fs::MetadataExt;
        let scratch = Scratch::new("exchange");
        let root = scratch.root();
        let (a, b) = (root.join("pages/a.dsn"), root.join("pages/b.dsn"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let original = fs::metadata(&a).unwrap().ino();
        let held = held(&[("pages/a.dsn", "a"), ("pages/b.dsn", "b")]);
        let changes = [change("pages/a.dsn", Some("A")), change("pages/b.dsn", Some("B"))];
        let (mut staged, mut placed) = (Vec::new(), None);
        let written = folder::write_observed(
            &root,
            &held,
            &changes,
            || Ok::<(), ()>(()),
            |path| {
                if path == "pages/b.dsn" {
                    let metadata = fs::symlink_metadata(&a).unwrap();
                    placed = Some((metadata.ino(), metadata.nlink(), fs::read(&a).unwrap()));
                }
                staged.push(staged_inodes(&scratch));
            },
        );
        assert!(written.is_ok(), "the save did not complete");
        let ([before, after], Some((inode, links, bytes))) = (staged.as_slice(), placed) else {
            panic!("{staged:?}")
        };
        assert_eq!(bytes, b"A");
        // The path holds the file staged for it, under that one name...
        let name = before.iter().find(|(_, staged)| *staged == inode).map(|(name, _)| name);
        assert!(name.is_some(), "{before:?}");
        assert_eq!(
            links, 1,
            "the new file was linked in beside its staged name, after the path was left without a file"
        );
        // ...and the original holds that name now.
        let moved = after.iter().find(|(staged, _)| Some(staged) == name).map(|(_, inode)| *inode);
        assert_eq!(moved, Some(original), "{after:?}");
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// Another editor makes a file at a path the save removed, while the
    /// save runs: the save cannot put the removed original back there, so
    /// it keeps that original in its staging folder and names it, it is
    /// refused as stale, and the host acknowledges nothing.
    #[test]
    fn a_save_keeps_and_names_a_removed_original_whose_path_another_editor_made_again() {
        let scratch = Scratch::new("recreated");
        let mut session = Session::new();
        let mut package = opened_package(&scratch, &mut session);
        let root = scratch.root();
        let (a, b) = (root.join("pages/a.dsn"), root.join("pages/b.dsn"));
        let (held_a, held_b) = (fs::read(&a).unwrap(), fs::read(&b).unwrap());
        let rename =
            object(vec![("op", text("rename")), ("target", text("pages/a.dsn")), ("name", text("c"))]);
        apply_first(&mut session, vec![rename, note("b", "Changed")]);
        let refused = package
            .save_observed(&mut session, Some(&Json::Number(1.0)), |path| {
                if path == "pages/b.dsn" {
                    assert!(!a.exists(), "the removal comes first");
                    fs::write(&a, "external").unwrap();
                }
            })
            .unwrap_err();
        assert_eq!(refused.get("code"), Some(&text("stale-disk")), "{}", refused.to_text());
        let named = Json::Array(vec![object(vec![("path", text("pages/a.dsn")), ("change", text("added"))])]);
        assert_eq!(refused.get("diagnostics"), Some(&named), "{}", refused.to_text());
        assert_eq!(fs::read(&a).unwrap(), b"external");
        assert_eq!(fs::read(&b).unwrap(), held_b);
        assert!(!root.join("pages/c.dsn").exists());
        let beside = scratch.beside();
        let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
        let staging = fs::canonicalize(scratch.0.join(staging)).unwrap();
        let kept: Vec<PathBuf> = fs::read_dir(&staging).unwrap().map(|entry| entry.unwrap().path()).collect();
        let [original] = kept.as_slice() else { panic!("one kept file: {kept:?}") };
        assert_eq!(fs::read(original).unwrap(), held_a);
        let message = refused.get("message").map(Json::to_text).unwrap_or_default();
        assert!(
            message.contains("could not put back pages/a.dsn")
                && message.contains(&original.display().to_string()),
            "{message}"
        );
        assert_eq!(package.stored.get("pages/a.dsn"), Some(&held_a));
        assert_eq!(package.stored.get("pages/b.dsn"), Some(&held_b));
        assert!(!package.stored.contains_key("pages/c.dsn"));
        assert_eq!(package.acknowledged, 0);
        assert_eq!(journal_acknowledged(&mut session), Some(Json::Number(0.0)));
    }

    /// After its last step, before it is judged or acknowledged, a save
    /// syncs each directory whose entries it changed, once: the directory
    /// of each file it replaced, added or removed, the directory each new
    /// directory is in, and its staging folder, which holds the originals.
    #[test]
    fn a_save_syncs_every_directory_whose_entries_it_changed() {
        let scratch = Scratch::new("sync");
        let root = scratch.root();
        fs::write(root.join("pages/a.dsn"), "a").unwrap();
        fs::write(root.join("pages/old.dsn"), "old").unwrap();
        let held = held(&[("pages/a.dsn", "a"), ("pages/old.dsn", "old")]);
        let changes = [
            change("pages/a.dsn", Some("A")),
            change("fresh/deep/b.dsn", Some("b")),
            change("pages/old.dsn", None),
        ];
        let mut synced = Vec::new();
        let written = folder::write_syncing::<()>(&root, &held, &changes, |directory| {
            synced.push(directory.to_path_buf());
            Ok(())
        });
        assert!(written.is_ok(), "the save did not complete");
        let staging = |directory: &PathBuf| {
            directory.parent() == root.parent()
                && directory.file_name().is_some_and(|name| name.to_string_lossy().starts_with(".pkg.save-"))
        };
        let mut named: Vec<String> = synced
            .iter()
            .map(|directory| match directory.strip_prefix(&root) {
                Ok(inner) => inner.to_string_lossy().into_owned(),
                Err(_) if staging(directory) => "staging".to_string(),
                Err(_) => directory.display().to_string(),
            })
            .collect();
        named.sort();
        assert_eq!(named, ["", "fresh", "fresh/deep", "pages", "staging"], "{synced:?}");
        assert_eq!(fs::read(root.join("fresh/deep/b.dsn")).unwrap(), b"b");
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// A directory that cannot be synced fails the save as a write that did
    /// not complete: it puts back each step that is still its own, and it
    /// keeps and names the original of a file another editor changed after
    /// its step; the host then updates nothing and acknowledges nothing.
    #[test]
    fn a_save_whose_directory_cannot_be_synced_fails_and_puts_back_its_steps() {
        let scratch = Scratch::new("unsynced");
        let root = scratch.root();
        let (a, b, c) = (root.join("pages/a.dsn"), root.join("pages/b.dsn"), root.join("pages/c.dsn"));
        fs::write(&a, "a").unwrap();
        fs::write(&c, "c").unwrap();
        let held = held(&[("pages/a.dsn", "a"), ("pages/c.dsn", "c")]);
        let changes = [
            change("pages/a.dsn", Some("A")),
            change("pages/b.dsn", Some("B")),
            change("pages/c.dsn", Some("C")),
        ];
        let written = folder::write_syncing::<()>(&root, &held, &changes, |directory| {
            if directory == root.join("pages") {
                fs::write(&c, "external").unwrap();
                return Err(std::io::Error::other("the disk refused"));
            }
            Ok(())
        });
        assert!(written.is_err(), "the save completed and kept {:?}", written.ok());
        let Err(folder::Failure::Failed(message)) = written else { panic!("the save did not fail") };
        assert!(message.contains("cannot sync the directory pages: the disk refused"), "{message}");
        assert!(
            message.contains("restored pages/a.dsn") && message.contains("removed the new pages/b.dsn"),
            "{message}"
        );
        assert!(message.contains("left pages/c.dsn as it is"), "{message}");
        assert_eq!(fs::read(&a).unwrap(), b"a");
        assert!(!b.exists());
        assert_eq!(fs::read(&c).unwrap(), b"external");
        let beside = scratch.beside();
        let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
        let staging = fs::canonicalize(scratch.0.join(staging)).unwrap();
        let kept: Vec<PathBuf> = fs::read_dir(&staging).unwrap().map(|entry| entry.unwrap().path()).collect();
        let [original] = kept.as_slice() else { panic!("one kept file: {kept:?}") };
        assert_eq!(fs::read(original).unwrap(), b"c");
        assert!(message.contains(&original.display().to_string()), "{message}");
    }

    /// Another editor writes a file between its step's read and the
    /// exchange, in place or by renaming a new file over it: the file the
    /// exchange displaced is not the one just read, so the save exchanges
    /// the two names back at once. The editor's file is at its path again,
    /// the save is refused as stale, naming the path, and the step before
    /// it is put back.
    #[cfg(unix)]
    #[test]
    fn a_save_exchanges_back_a_file_that_changed_between_its_read_and_its_exchange() {
        use std::os::unix::fs::{FileExt, MetadataExt};
        for in_place in [true, false] {
            let scratch = Scratch::new("exchange-back");
            let root = scratch.root();
            let (a, b) = (root.join("pages/a.dsn"), root.join("pages/b.dsn"));
            fs::write(&a, "a").unwrap();
            fs::write(&b, "b").unwrap();
            let original = fs::metadata(&a).unwrap().ino();
            let held = held(&[("pages/a.dsn", "a"), ("pages/b.dsn", "b")]);
            let changes = [change("pages/a.dsn", Some("A")), change("pages/b.dsn", Some("B"))];
            let mut editor = None;
            let written = folder::write_exchanging::<()>(
                &root,
                &held,
                &changes,
                |_| {},
                |from, to| {
                    if to == b && editor.is_none() {
                        if in_place {
                            let file = fs::OpenOptions::new().write(true).open(&b).unwrap();
                            file.write_all_at(b"X", 0).unwrap();
                        } else {
                            let other = scratch.0.join("other");
                            fs::write(&other, "X").unwrap();
                            fs::rename(&other, &b).unwrap();
                        }
                        editor = Some(fs::metadata(&b).unwrap().ino());
                    }
                    desen_cli::distribution::filesystem::exchange(from, to)
                },
            );
            let Err(folder::Failure::Stale { path, change, report }) = written else {
                panic!("the save was not refused as stale")
            };
            assert_eq!((path.as_str(), change), ("pages/b.dsn", "changed"));
            assert_eq!(fs::read(&b).unwrap(), b"X");
            assert_eq!(Some(fs::metadata(&b).unwrap().ino()), editor);
            assert_eq!(fs::read(&a).unwrap(), b"a");
            assert_eq!(fs::metadata(&a).unwrap().ino(), original);
            assert!(
                report.contains("restored pages/a.dsn") && report.contains("the package is as it was"),
                "{report}"
            );
            assert_eq!(scratch.beside(), Vec::<String>::new());
        }
    }

    /// When the file an exchange displaced is not the one its step read and
    /// the two names cannot be exchanged back, the save keeps both and names
    /// them as a recovery receipt: its own file stays at the path, the other
    /// file in the staging folder. It is refused, so nothing is
    /// acknowledged.
    #[test]
    fn a_save_that_cannot_exchange_back_keeps_and_names_both_files() {
        let scratch = Scratch::new("stuck");
        let root = scratch.root();
        let a = root.join("pages/a.dsn");
        fs::write(&a, "a").unwrap();
        let held = held(&[("pages/a.dsn", "a")]);
        let changes = [change("pages/a.dsn", Some("A"))];
        let mut calls = 0;
        let written = folder::write_exchanging::<()>(
            &root,
            &held,
            &changes,
            |_| {},
            |from, to| {
                if to == a {
                    calls += 1;
                    if calls > 1 {
                        return Err("the disk refused".to_string());
                    }
                    fs::write(scratch.0.join("other"), "X").unwrap();
                    fs::rename(scratch.0.join("other"), &a).unwrap();
                }
                desen_cli::distribution::filesystem::exchange(from, to)
            },
        );
        let Err(folder::Failure::Stale { path, change, report }) = written else {
            panic!("the save was not refused as stale")
        };
        assert_eq!((path.as_str(), change), ("pages/a.dsn", "changed"));
        assert_eq!(fs::read(&a).unwrap(), b"A");
        let beside = scratch.beside();
        let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
        let staging = fs::canonicalize(scratch.0.join(staging)).unwrap();
        let kept: Vec<PathBuf> = fs::read_dir(&staging).unwrap().map(|entry| entry.unwrap().path()).collect();
        let [other] = kept.as_slice() else { panic!("one kept file: {kept:?}") };
        assert_eq!(fs::read(other).unwrap(), b"X");
        assert!(
            report.contains("could not exchange back the file found at pages/a.dsn (the disk refused)")
                && report.contains("pages/a.dsn holds this save's file")
                && report.contains(&other.display().to_string()),
            "{report}"
        );
        assert!(!report.contains("as it was"), "{report}");
    }

    /// Where two names cannot be exchanged in one step, a replace could not
    /// keep its path whole, so a save refuses before it changes anything:
    /// no step runs and nothing stays beside the package.
    #[cfg(unix)]
    #[test]
    fn a_save_refuses_before_any_change_where_names_cannot_be_exchanged() {
        use std::os::unix::fs::MetadataExt;
        let scratch = Scratch::new("no-exchange");
        let root = scratch.root();
        let a = root.join("pages/a.dsn");
        fs::write(&a, "a").unwrap();
        let inode = fs::metadata(&a).unwrap().ino();
        let held = held(&[("pages/a.dsn", "a")]);
        let changes = [change("pages/a.dsn", Some("A")), change("pages/b.dsn", Some("B"))];
        let mut steps = Vec::new();
        let written = folder::write_exchanging::<()>(
            &root,
            &held,
            &changes,
            |path| steps.push(path.to_string()),
            |_, _| Err("not on this filesystem".to_string()),
        );
        let Err(folder::Failure::Failed(message)) = written else { panic!("the save did not refuse") };
        assert!(
            message.contains("cannot exchange two names")
                && message.contains("not on this filesystem")
                && message.contains("nothing in the package changed"),
            "{message}"
        );
        assert!(steps.is_empty(), "{steps:?}");
        assert_eq!(fs::read(&a).unwrap(), b"a");
        assert_eq!(fs::metadata(&a).unwrap().ino(), inode);
        assert!(!root.join("pages/b.dsn").exists());
        assert_eq!(scratch.beside(), Vec::<String>::new());
    }

    /// A stopped save puts back a completed replace by exchanging the two
    /// names again, only while the path holds exactly the file it placed:
    /// the original returns under its own identity, and a file another
    /// editor changed after its step is left as it is, its original kept
    /// and named.
    #[cfg(unix)]
    #[test]
    fn a_stopped_save_exchanges_back_only_the_files_it_still_placed() {
        use std::os::unix::fs::MetadataExt;
        let scratch = Scratch::new("rollback");
        let root = scratch.root();
        let (a, b) = (root.join("pages/a.dsn"), root.join("pages/b.dsn"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let original = fs::metadata(&a).unwrap().ino();
        let held = held(&[("pages/a.dsn", "a"), ("pages/b.dsn", "b")]);
        let changes = [
            change("pages/a.dsn", Some("A")),
            change("pages/b.dsn", Some("B")),
            change("fresh/c.dsn", Some("c")),
        ];
        let mut exchanged = Vec::new();
        let written = folder::write_exchanging::<()>(
            &root,
            &held,
            &changes,
            |path| {
                if path == "fresh/c.dsn" {
                    fs::write(&b, "external").unwrap();
                    // A file where the step needs a directory fails it.
                    fs::write(root.join("fresh"), "file").unwrap();
                }
            },
            |from, to| {
                if let Ok(inner) = to.strip_prefix(&root) {
                    exchanged.push(inner.to_string_lossy().into_owned());
                }
                desen_cli::distribution::filesystem::exchange(from, to)
            },
        );
        let Err(folder::Failure::Failed(message)) = written else { panic!("the save did not fail") };
        assert!(message.contains("cannot write fresh/c.dsn"), "{message}");
        assert!(message.contains("restored pages/a.dsn"), "{message}");
        assert!(message.contains("left pages/b.dsn as it is"), "{message}");
        assert_eq!(exchanged, ["pages/a.dsn", "pages/b.dsn", "pages/a.dsn"]);
        assert_eq!(fs::read(&a).unwrap(), b"a");
        assert_eq!(fs::metadata(&a).unwrap().ino(), original);
        assert_eq!(fs::read(&b).unwrap(), b"external");
        let beside = scratch.beside();
        let [staging] = beside.as_slice() else { panic!("one staging folder: {beside:?}") };
        let staging = fs::canonicalize(scratch.0.join(staging)).unwrap();
        let kept: Vec<PathBuf> = fs::read_dir(&staging).unwrap().map(|entry| entry.unwrap().path()).collect();
        let [kept_b] = kept.as_slice() else { panic!("one kept file: {kept:?}") };
        assert_eq!(fs::read(kept_b).unwrap(), b"b");
        assert!(message.contains(&kept_b.display().to_string()), "{message}");
    }

    /// Another editor writes an original the save moved out, through a
    /// descriptor it opened before the save, after every judgment and right
    /// before the save releases what it staged. What the release itself
    /// reads of that original is external content like any other: the save
    /// is refused as stale, naming the path; the steps still its own are put
    /// back, so the edited original takes its path again with the editor's
    /// bytes; the host keeps the files it held and acknowledges nothing.
    /// Once the disk is as the host held it, the save writes and
    /// acknowledges.
    #[cfg(unix)]
    #[test]
    fn a_save_whose_original_changed_right_before_its_release_is_refused_and_acknowledges_nothing() {
        use std::os::unix::fs::FileExt;
        let scratch = Scratch::new("release");
        let mut session = Session::new();
        let mut package = opened_package(&scratch, &mut session);
        let root = scratch.root();
        let (a, b) = (root.join("pages/a.dsn"), root.join("pages/b.dsn"));
        let (held_a, held_b) = (fs::read(&a).unwrap(), fs::read(&b).unwrap());
        apply_first(&mut session, vec![note("a", "Changed"), note("b", "Changed")]);
        let end = session.change_set_files().unwrap().files;
        let editor = fs::OpenOptions::new().write(true).open(&a).unwrap();
        let external = vec![b'X'; held_a.len()];
        let saved = package.save_releasing(
            &mut session,
            Some(&Json::Number(1.0)),
            |_| {},
            reopened,
            || editor.write_all_at(&external, 0).unwrap(),
        );
        assert!(
            saved.is_err(),
            "the save completed: {}",
            saved.as_ref().map_or(String::new(), Json::to_text)
        );
        let refused = saved.unwrap_err();
        assert_eq!(refused.get("code"), Some(&text("stale-disk")), "{}", refused.to_text());
        let named =
            Json::Array(vec![object(vec![("path", text("pages/a.dsn")), ("change", text("changed"))])]);
        assert_eq!(refused.get("diagnostics"), Some(&named));
        assert_eq!(fs::read(&a).unwrap(), external);
        assert_eq!(fs::read(&b).unwrap(), held_b);
        assert_eq!(package.stored.get("pages/a.dsn"), Some(&held_a));
        assert_eq!(package.stored.get("pages/b.dsn"), Some(&held_b));
        assert_eq!(package.acknowledged, 0);
        assert_eq!(journal_acknowledged(&mut session), Some(Json::Number(0.0)));
        let message = refused.get("message").map(Json::to_text).unwrap_or_default();
        assert!(message.contains("restored pages/b.dsn, pages/a.dsn; the package is as it was"), "{message}");
        assert_eq!(scratch.beside(), Vec::<String>::new());

        fs::write(&a, &held_a).unwrap();
        let saved = package.save(&mut session, Some(&Json::Number(1.0))).unwrap();
        assert_eq!(saved.get("written"), Some(&Json::Bool(true)), "{}", saved.to_text());
        assert_eq!(saved.get("kept"), Some(&Json::Array(Vec::new())), "{}", saved.to_text());
        assert_eq!(fs::read(&a).unwrap(), end["pages/a.dsn"]);
        assert_eq!(fs::read(&b).unwrap(), end["pages/b.dsn"]);
        assert_eq!(package.acknowledged, 1);
        assert_eq!(journal_acknowledged(&mut session), Some(Json::Number(1.0)));
    }
}
