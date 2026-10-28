//! Explicit disk reconciliation, reviewed before Save. The existing folder
//! writer retains every atomic exchange, rollback and release-time check.

use std::collections::BTreeMap;

use desen_core::authoring::Session;
use desen_core::base::json::Json;
use desen_core::editor::merge::{self, Conflict, Reason, Side};

use super::folder::{Change, Failure, Files};
use super::{Package, error, folder, object, reopened, stamp, text};

pub(super) struct Preview {
    token: String,
    revision: String,
    sequence: usize,
    base: Files,
    ours: Files,
    theirs: Files,
    conflicts: Vec<Conflict>,
}

impl Package {
    /// Captures the exact disk version and accepted checkpoint reviewed by
    /// the caller. This operation changes neither disk nor the session.
    pub(super) fn merge_preview(&mut self, session: &Session, request: &Json) -> Result<Json, Json> {
        if request.get("merge_token").is_some() || request.get("resolutions").is_some() {
            return Err(error(
                "invalid-request",
                "A merge preview takes no token or resolutions.",
                Vec::new(),
            ));
        }
        let revision = match request.get("expected_revision") {
            Some(Json::String(revision)) if Some(revision.clone()) == session.revision() => revision.clone(),
            _ => {
                return Err(error("stale-revision", "Read the current document before merging.", Vec::new()));
            }
        };
        let changed = session.change_set_files()?;
        if changed.pending != 0 {
            return Err(error(
                "pending-merge",
                "Finish or cancel pending transactions before reconciling disk changes.",
                Vec::new(),
            ));
        }
        let sequence = sequence(request.get("expected_sequence"))?;
        if changed.record.get("sequence") != Some(&Json::Number(sequence as f64)) {
            return Err(error("stale-sequence", "Read the change set before merging.", Vec::new()));
        }
        let now = folder::read(&self.root).map_err(|e| error("stale-disk", e.message(), Vec::new()))?;
        if !now.not_regular.is_empty() {
            return Err(error(
                "stale-disk",
                "The package contains entries the host never follows.",
                now.not_regular.iter().map(|p| text(p)).collect(),
            ));
        }
        // Only checkpoint changes belong to ours: unrelated raw disk bytes
        // must not turn into edits merely because a snapshot is canonical.
        let mut ours = self.stored.clone();
        for change in self.changes(&changed.record, &changed.files)? {
            match change.after {
                Some(bytes) => {
                    ours.insert(change.path, bytes);
                }
                None => {
                    ours.remove(&change.path);
                }
            }
        }
        let mut merged = semantic_merge(&self.stored, &ours, &now.files, &BTreeMap::new());
        // The combined source can require a different minor than either
        // side alone. Only a fully parsed result has derived metadata.
        if merged.conflicts.is_empty() {
            desen_core::editor::requirements::refresh_files(&mut merged.files).map_err(|d| {
                error(
                    "parse-failed",
                    "Cannot calculate merged requirements.",
                    d.iter().map(|d| text(&d.message)).collect(),
                )
            })?;
        }
        self.merge_sequence = self.merge_sequence.checked_add(1).ok_or_else(|| {
            error("revision-overflow", "The merge preview sequence is exhausted.", Vec::new())
        })?;
        let token = format!("merge-{}", self.merge_sequence);
        let conflicts = merged
            .conflicts
            .iter()
            .map(|conflict| {
                let path = conflict.identity.split('#').next().unwrap_or(&conflict.identity);
                object(vec![
                    ("identity", text(&conflict.identity)),
                    ("reason", text(reason(&conflict.reason))),
                    ("path", text(path)),
                ])
            })
            .collect();
        let conflicted_paths: std::collections::BTreeSet<_> =
            merged.conflicts.iter().map(|c| c.identity.split('#').next().unwrap_or(&c.identity)).collect();
        let versions = Json::Object(
            conflicted_paths
                .into_iter()
                .map(|path| {
                    (
                        path.to_string(),
                        object(vec![
                            ("base", version(self.stored.get(path))),
                            ("ours", version(ours.get(path))),
                            ("theirs", version(now.files.get(path))),
                        ]),
                    )
                })
                .collect(),
        );
        let result = object(vec![
            ("merge_token", text(&token)),
            ("expected_revision", text(&revision)),
            ("sequence", Json::Number(sequence as f64)),
            ("conflicts", Json::Array(conflicts)),
            ("versions", versions),
            (
                "candidate",
                Json::Object(
                    difference(&now.files, &merged.files)
                        .iter()
                        .map(|c| (c.path.clone(), version(c.after.as_ref())))
                        .collect(),
                ),
            ),
            (
                "files",
                Json::Array(
                    difference(&now.files, &merged.files)
                        .iter()
                        .map(|c| {
                            object(vec![
                                ("path", text(&c.path)),
                                ("before", stamp(now.files.get(&c.path))),
                                ("after", stamp(c.after.as_ref())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]);
        self.merge_preview = Some(Preview {
            token,
            revision,
            sequence,
            base: self.stored.clone(),
            ours,
            theirs: now.files,
            conflicts: merged.conflicts,
        });
        Ok(result)
    }

    /// Saves only a previously reviewed merge, guarded by both the live
    /// revision and the complete captured disk snapshot. An unresolved
    /// conflict writes nothing; decisions never become conflict markers.
    pub(super) fn save_merge(&mut self, session: &mut Session, request: &Json) -> Result<Json, Json> {
        let preview = self
            .merge_preview
            .as_ref()
            .ok_or_else(|| error("unknown-merge", "Read a merge preview first.", Vec::new()))?;
        if request.get("merge_token") != Some(&text(&preview.token)) {
            return Err(error("unknown-merge", "This merge preview is no longer current.", Vec::new()));
        }
        if session.revision().as_deref() != Some(&preview.revision)
            || request.get("expected_revision") != Some(&text(&preview.revision))
        {
            return Err(error(
                "stale-revision",
                "The document changed after this merge was reviewed.",
                Vec::new(),
            ));
        }
        if sequence(request.get("expected_sequence"))? != preview.sequence || self.stored != preview.base {
            return Err(error(
                "stale-sequence",
                "The stored checkpoint changed after this merge was reviewed.",
                Vec::new(),
            ));
        }
        let choices = decisions(request.get("resolutions"), &preview.conflicts)?;
        let mut merged = semantic_merge(&preview.base, &preview.ours, &preview.theirs, &choices);
        if !merged.conflicts.is_empty() {
            return Err(error(
                "merge-conflicts",
                "Choose ours or theirs for every conflict before saving.",
                merged
                    .conflicts
                    .iter()
                    .map(|c| {
                        object(vec![("identity", text(&c.identity)), ("reason", text(reason(&c.reason)))])
                    })
                    .collect(),
            ));
        }
        desen_core::editor::requirements::refresh_files(&mut merged.files).map_err(|d| {
            error(
                "parse-failed",
                "Cannot calculate merged requirements.",
                d.iter().map(|d| text(&d.message)).collect(),
            )
        })?;
        let expected = &preview.theirs;
        let unchanged = || {
            let now = folder::read(&self.root).map_err(|e| error("stale-disk", e.message(), Vec::new()))?;
            let differences = folder::differences(expected, &now);
            if differences.is_empty() {
                Ok(())
            } else {
                Err(error(
                    "stale-disk",
                    "Disk changed after this merge was reviewed; read a fresh preview.",
                    differences
                        .iter()
                        .map(|(path, change)| object(vec![("path", text(path)), ("change", text(change))]))
                        .collect(),
                ))
            }
        };
        unchanged()?;
        // All fallible session work precedes I/O. This opaque token contains
        // the validated next document/journal, accepted only after the real
        // folder writer has synced, re-opened and released the saved set.
        let prepared = session.prepare_reconciled_save(&preview.revision, preview.sequence, &merged.files)?;
        let changes = difference(expected, &merged.files);
        let kept = if changes.is_empty() {
            Vec::new()
        } else {
            folder::save_releasing(&self.root, expected, &changes, unchanged, reopened, |_| {}, || {})
                .map_err(|failure| match failure {
                    Failure::Refused(refusal) => refusal,
                    Failure::Stale { path, change, report } => error(
                        "stale-disk",
                        format!("{path} was {change}{report}"),
                        vec![object(vec![("path", text(&path)), ("change", text(change))])],
                    ),
                    Failure::Unopened { refusal, report } => super::reported(refusal, &report),
                    Failure::Failed(message) => error("write-failed", message, Vec::new()),
                })?
        };
        let stamps = changes
            .iter()
            .map(|c| {
                object(vec![
                    ("path", text(&c.path)),
                    ("before", stamp(expected.get(&c.path))),
                    ("after", stamp(c.after.as_ref())),
                ])
            })
            .collect();
        let sequence = preview.sequence;
        prepared.accept();
        if let Some(scope) = session.scope() {
            self.scope = scope.clone();
        }
        self.stored = merged.files;
        self.acknowledged = sequence;
        self.merge_preview = None;
        Ok(object(vec![
            ("sequence", Json::Number(sequence as f64)),
            ("written", Json::Bool(!changes.is_empty())),
            ("merged", Json::Bool(true)),
            ("files", Json::Array(stamps)),
            ("kept", Json::Array(kept.iter().map(|p| text(p)).collect())),
        ]))
    }
}

fn sequence(value: Option<&Json>) -> Result<usize, Json> {
    match value {
        Some(Json::Number(n)) if *n >= 0.0 && n.fract() == 0.0 && *n <= 9_007_199_254_740_991.0 => {
            Ok(*n as usize)
        }
        _ => Err(error(
            "invalid-request",
            "expected_sequence must be a nonnegative whole checkpoint number.",
            Vec::new(),
        )),
    }
}

fn decisions(value: Option<&Json>, conflicts: &[Conflict]) -> Result<BTreeMap<String, Side>, Json> {
    let mut choices = BTreeMap::new();
    let members = match value {
        None => return Ok(choices),
        Some(Json::Object(members)) => members,
        _ => {
            return Err(error(
                "invalid-request",
                "resolutions must map conflict identities to ours or theirs.",
                Vec::new(),
            ));
        }
    };
    for (id, value) in members {
        if !conflicts.iter().any(|c| c.identity == *id) || choices.contains_key(id) {
            return Err(error(
                "invalid-resolution",
                "A resolution must name a current conflict exactly once.",
                Vec::new(),
            ));
        }
        let side = match value {
            Json::String(side) if side == "ours" => Side::Ours,
            Json::String(side) if side == "theirs" => Side::Theirs,
            _ => return Err(error("invalid-resolution", "Choose ours or theirs.", Vec::new())),
        };
        choices.insert(id.clone(), side);
    }
    Ok(choices)
}

fn difference(before: &Files, after: &Files) -> Vec<Change> {
    let paths: std::collections::BTreeSet<_> = before.keys().chain(after.keys()).collect();
    paths
        .into_iter()
        .filter(|path| before.get(*path) != after.get(*path))
        .map(|path| Change { path: path.clone(), after: after.get(path).cloned() })
        .collect()
}

fn version(bytes: Option<&Vec<u8>>) -> Json {
    match bytes {
        None => Json::Null,
        Some(bytes) => object(vec![
            ("stamp", stamp(Some(bytes))),
            ("text", std::str::from_utf8(bytes).ok().map_or(Json::Null, text)),
        ]),
    }
}

fn reason(reason: &Reason) -> &'static str {
    match reason {
        Reason::Content => "content",
        Reason::DeleteModify => "delete-modify",
        Reason::AddAdd => "add-add",
        Reason::Order => "order",
        Reason::Unparsed => "unparsed",
        Reason::WholeFile => "whole-file",
    }
}

/// Derived metadata does not create a designer conflict. These copies are
/// semantic merge inputs only: the writer still guards the exact raw disk
/// snapshot. An unparsed version stays byte-exact for the native unparsed
/// conflict rule; no parser diagnostic is accepted by durable Save.
fn semantic_merge(
    base: &Files,
    ours: &Files,
    theirs: &Files,
    choices: &BTreeMap<String, Side>,
) -> merge::Merged {
    let normalized = |files: &Files| {
        let mut files = files.clone();
        let _ = desen_core::editor::requirements::refresh_files(&mut files);
        files
    };
    merge::merge(&normalized(base), &normalized(ours), &normalized(theirs), choices)
}
