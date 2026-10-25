use std::collections::BTreeSet;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use desen_agent::{context, tool::Tool};
use desen_core::authoring::{CommandTransaction, Session};
use desen_core::base::json::Json;
use desen_core::editor::{self, Command, Page, ThingRef};
use desen_core::value::Value;

use super::{
    Failure, FailureKind, Generation, Jobs, Proposal, Provider, ProviderEvent, Scope, Start, Transport,
    retained_start_bytes, string_bytes,
};

pub(super) struct Journal<'a> {
    pub session: &'a mut Session,
    pub saved: &'a std::sync::mpsc::Receiver<super::live::Saved>,
    pub published: &'a mut usize,
}

impl Jobs {
    pub(super) fn generate(
        &self,
        owner: (&Scope, &str),
        request: &Start,
        source: (Provider, &Json),
        cancelled: Arc<AtomicBool>,
        transport: &mut dyn Transport,
        journal: Journal<'_>,
    ) -> Result<Option<Proposal>, Failure> {
        let (provider, initial) = source;
        let Journal { session, saved, published } = journal;
        let mut diagnostics = AuthoringDiagnostics::default();
        let result = (|| {
            let (scope, id) = owner;
            scope.require_active()?;
            if transport.authorize(&scope.account, &request.connection, &request.model)? != provider {
                return Err(Failure::new(FailureKind::Permission));
            }
            if cancelled.load(Ordering::Acquire) || scope.is_cancelled() {
                return Err(Failure::new(FailureKind::InvalidState));
            }
            let model_initial = model_snapshot(initial);
            // The session is opened with the work's scope and offers no `open`
            // before the model's turn; the tool's agent rule is the shared one.
            let rule = Tool::new(&super::guidance::methods()?, "");
            let initial_document =
                session.document().cloned().ok_or_else(|| Failure::new(FailureKind::InvalidProposal))?;
            let authoring_revision =
                session.revision().ok_or_else(|| Failure::new(FailureKind::InvalidProposal))?;
            if cancelled.load(Ordering::Acquire) || scope.is_cancelled() {
                return Err(Failure::new(FailureKind::InvalidState));
            }
            transport.begin(Generation {
                account: &scope.account,
                connection: &request.connection,
                model: &request.model,
                prompt: &request.prompt,
                snapshot: &model_initial,
                scope: request.scope.clone(),
                authoring_revision: &authoring_revision,
                cancelled: cancelled.clone(),
                auth_cancelled: scope.auth_cancelled.clone(),
                auth_deadline: scope.auth_deadline,
                editor_lease: scope.lease.clone(),
            })?;
            let mut transactions = Vec::new();
            let mut calls = BTreeSet::new();
            let baseline = retained_start_bytes(request, initial);
            let mut retained_bytes = baseline;
            let mut progress_bytes = 0usize;
            for _ in 0..self.limits.steps {
                if cancelled.load(Ordering::Acquire) || scope.is_cancelled() {
                    return Err(Failure::new(FailureKind::InvalidState));
                }
                self.receive_saves(scope, id, session, saved)?;
                self.offer_checkpoint(scope, id, session, published, retained_bytes)?;
                let event = transport.next()?;
                self.receive_saves(scope, id, session, saved)?;
                self.offer_checkpoint(scope, id, session, published, retained_bytes)?;
                if cancelled.load(Ordering::Acquire) || scope.is_cancelled() {
                    return Err(Failure::new(FailureKind::InvalidState));
                }
                match event {
                    Some(ProviderEvent::Progress(progress)) => {
                        let next_bytes = string_bytes(&progress);
                        retained_bytes =
                            retained_bytes.saturating_sub(progress_bytes).saturating_add(next_bytes);
                        if retained_bytes > self.limits.bytes {
                            return Err(Failure::new(FailureKind::ResourceLimit));
                        }
                        self.progress(scope, id, progress, retained_bytes)?;
                        progress_bytes = next_bytes;
                    }
                    Some(ProviderEvent::ToolCall { id, request: tool }) => {
                        retained_bytes = retained_bytes.saturating_add(string_bytes(&id));
                        if id.len() > self.limits.bytes
                            || !calls.insert(id.clone())
                            || tool.to_text().len() > self.limits.bytes
                            || retained_bytes > self.limits.bytes
                        {
                            return Err(Failure::new(FailureKind::ResourceLimit));
                        }
                        self.keep_producer(scope, owner.1, retained_bytes)?;
                        let arguments = Json::Object(vec![("request".into(), tool.clone())]);
                        let response = match rule.validate(&arguments) {
                            Ok(request) => session.handle(request),
                            Err(invalid) => invalid.response(),
                        };
                        if response.to_text().len() > self.limits.bytes {
                            return Err(Failure::new(FailureKind::ResourceLimit));
                        }
                        diagnostics.record(&tool, &response);
                        if let Some(transaction) = session.take_applied_transaction() {
                            diagnostics.accepted_transactions =
                                diagnostics.accepted_transactions.saturating_add(1);
                            let encoded = transaction
                                .to_json()
                                .map_err(|_| Failure::new(FailureKind::InvalidProposal))?;
                            if !request.live {
                                retained_bytes = retained_bytes.saturating_add(encoded.to_text().len());
                                if retained_bytes > self.limits.bytes {
                                    return Err(Failure::new(FailureKind::ResourceLimit));
                                }
                                transactions.push(transaction);
                            }
                        }
                        if cancelled.load(Ordering::Acquire) || scope.is_cancelled() {
                            return Err(Failure::new(FailureKind::InvalidState));
                        }
                        let method = match tool.get("method") {
                            Some(Json::String(method)) if DIAGNOSTIC_METHODS.contains(&method.as_str()) => {
                                method.as_str()
                            }
                            _ => "other",
                        };
                        let outcome = if response.get("ok") == Some(&Json::Bool(true)) {
                            "accepted"
                        } else {
                            "refused"
                        };
                        self.record(
                            scope,
                            owner.1,
                            "tool",
                            format!("{method}: {outcome}"),
                            None,
                            retained_bytes,
                        )?;
                        self.offer_checkpoint(scope, owner.1, session, published, retained_bytes)?;
                        transport.tool_result(&id, &model_response(response))?;
                    }
                    Some(ProviderEvent::Completed) => {
                        if request.live {
                            let end = session
                                .change_set_files()
                                .map_err(|_| Failure::new(FailureKind::InvalidProposal))?;
                            if end.pending != 0 {
                                return Err(Failure::new(FailureKind::InvalidProposal));
                            }
                            return Ok(None);
                        }
                        let budget = self
                            .limits
                            .bytes
                            .checked_sub(
                                baseline
                                    .saturating_add(progress_bytes)
                                    .saturating_add(self.trace_bytes(scope, id)?),
                            )
                            .ok_or_else(|| Failure::new(FailureKind::ResourceLimit))?;
                        let result =
                            proposal(request, initial, &initial_document, session, &transactions, budget)?;
                        return Ok(Some(result));
                    }
                    None => return Err(Failure::new(FailureKind::InterruptedStream)),
                }
                if retained_bytes.saturating_add(self.trace_bytes(scope, owner.1)?) > self.limits.bytes {
                    return Err(Failure::new(FailureKind::ResourceLimit));
                }
            }
            Err(Failure::new(FailureKind::ResourceLimit))
        })();
        diagnostics.report(&result);
        result
    }
}

const DIAGNOSTIC_METHODS: [&str; 19] = [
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
    "other",
];
const DIAGNOSTIC_ERRORS: [&str; 26] = [
    "builder-complete",
    "command-refused",
    "evaluation-failed",
    "internal-error",
    "invalid-input",
    "invalid-json",
    "invalid-request",
    "invalid-tool-input",
    "invalid-transaction",
    "method-not-offered",
    "no-document",
    "out-of-scope",
    "parse-failed",
    "policy-weakened",
    "request-too-large",
    "revision-exhausted",
    "stale-revision",
    "unknown-builder",
    "unknown-proposal",
    "unprintable-document",
    "unprintable-value",
    "unsupported-api",
    "unsupported-method",
    "unsupported-query",
    "value-parse-failed",
    "other",
];

#[derive(Default)]
struct AuthoringDiagnostics {
    calls: usize,
    accepted_transactions: usize,
    methods: [[usize; 2]; DIAGNOSTIC_METHODS.len()],
    errors: [usize; DIAGNOSTIC_ERRORS.len()],
}

impl AuthoringDiagnostics {
    fn record(&mut self, request: &Json, response: &Json) {
        self.calls = self.calls.saturating_add(1);
        let method = match request.get("method") {
            Some(Json::String(value)) => value.as_str(),
            _ => "",
        };
        let method = DIAGNOSTIC_METHODS
            .iter()
            .position(|candidate| *candidate == method)
            .unwrap_or(DIAGNOSTIC_METHODS.len() - 1);
        let ok = response.get("ok") == Some(&Json::Bool(true));
        let count = &mut self.methods[method][usize::from(!ok)];
        *count = count.saturating_add(1);
        if !ok {
            let code = match response.get("error").and_then(|error| error.get("code")) {
                Some(Json::String(value)) => value.as_str(),
                _ => "",
            };
            let code = DIAGNOSTIC_ERRORS
                .iter()
                .position(|candidate| *candidate == code)
                .unwrap_or(DIAGNOSTIC_ERRORS.len() - 1);
            self.errors[code] = self.errors[code].saturating_add(1);
        }
    }

    fn report<T>(&self, result: &Result<T, Failure>) {
        if !result.as_ref().is_err_and(|failure| {
            matches!(
                failure.kind,
                FailureKind::InvalidProposal | FailureKind::ResourceLimit | FailureKind::Timeout
            )
        }) {
            return;
        }
        let methods = DIAGNOSTIC_METHODS
            .iter()
            .zip(&self.methods)
            .filter(|(_, counts)| counts.iter().any(|count| *count != 0))
            .map(|(name, counts)| {
                (
                    (*name).into(),
                    Json::Object(vec![
                        ("ok".into(), Json::Number(counts[0] as f64)),
                        ("error".into(), Json::Number(counts[1] as f64)),
                    ]),
                )
            })
            .collect();
        let errors = DIAGNOSTIC_ERRORS
            .iter()
            .zip(&self.errors)
            .filter(|(_, count)| **count != 0)
            .map(|(name, count)| ((*name).into(), Json::Number(*count as f64)))
            .collect();
        let summary = Json::Object(vec![
            ("calls".into(), Json::Number(self.calls as f64)),
            ("accepted_transactions".into(), Json::Number(self.accepted_transactions as f64)),
            ("methods".into(), Json::Object(methods)),
            ("errors".into(), Json::Object(errors)),
        ]);
        use std::io::Write;
        let _ = writeln!(std::io::stderr().lock(), "Desen AI authoring rejected: {}", summary.to_text());
    }
}

/// The private Session of `request`, opened with its work scope and offering
/// every method but `open`, before any model call: a session opened with a
/// scope opens no other, and the model never reopens it.
pub(super) fn open(request: &Start) -> Result<Session, Failure> {
    let mut session = Session::new();
    call(
        &mut session,
        "open",
        vec![("files", request.files.clone()), ("scope", context::scope_json(&request.scope))],
    )?;
    session.offer(super::guidance::methods()?);
    let revision = session.revision().ok_or_else(|| Failure::new(FailureKind::InvalidProposal))?;
    call(
        &mut session,
        "apply",
        vec![
            ("expected_revision", text(&revision)),
            ("commands", Json::Array(Vec::new())),
            ("page", optional(&request.page)),
            ("selection", optional(&request.selection)),
        ],
    )?;
    session.take_applied_transaction();
    Ok(session)
}

pub(super) fn call(
    session: &mut Session,
    method: &str,
    mut fields: Vec<(&str, Json)>,
) -> Result<Json, Failure> {
    let mut request = vec![("api".into(), Json::Number(1.0)), ("method".into(), text(method))];
    request.extend(fields.drain(..).map(|(name, value)| (name.to_string(), value)));
    let response = session.handle(&Json::Object(request));
    if response.get("ok") != Some(&Json::Bool(true)) {
        return Err(Failure::new(FailureKind::InvalidProposal));
    }
    response.get("result").cloned().ok_or_else(|| Failure::new(FailureKind::InvalidProposal))
}

fn proposal(
    request: &Start,
    initial: &Json,
    initial_document: &Value,
    generated: &mut Session,
    transactions: &[CommandTransaction],
    budget: usize,
) -> Result<Proposal, Failure> {
    let candidate = proposal_stage("inspect", call(generated, "inspect", Vec::new()))?;
    if transactions.is_empty() {
        return proposal_stage("no-accepted-apply", Err(Failure::new(FailureKind::InvalidProposal)));
    }
    if candidate.get("files") == initial.get("files") {
        return proposal_stage("unchanged-source", Err(Failure::new(FailureKind::InvalidProposal)));
    }
    // Core's acceptance: the accepted document is runnable and the session's
    // review, from the opened document to it, has no blocking finding.
    let checked = proposal_stage("check", call(generated, "check", Vec::new()))?;
    if checked.get("runnable") != Some(&Json::Bool(true)) {
        return proposal_stage("not-runnable", Err(Failure::new(FailureKind::InvalidProposal)));
    }
    let reviewed = proposal_stage("review", call(generated, "review", Vec::new()))?;
    if reviewed.get("blocking") != Some(&Json::Bool(false)) {
        return proposal_stage("review-blocking", Err(Failure::new(FailureKind::InvalidProposal)));
    }
    let mut replay = proposal_stage("transaction-open", open(request))?;
    let mut commands = Vec::new();
    for transaction in transactions {
        let encoded = proposal_stage(
            "transaction-codec",
            transaction.to_json().map_err(|_| Failure::new(FailureKind::InvalidProposal)),
        )?;
        let revision = proposal_stage(
            "transaction-revision",
            replay.revision().ok_or_else(|| Failure::new(FailureKind::InvalidProposal)),
        )?;
        // Read the existing editor's effective context, including its launch-page
        // fallback, rather than inventing a second rule for null/unknown pages.
        let context = proposal_stage(
            "transaction-context",
            call(
                &mut replay,
                "apply",
                vec![
                    ("expected_revision", text(&revision)),
                    ("commands", Json::Array(Vec::new())),
                    ("page", optional(&transaction.page)),
                    ("selection", optional(&transaction.selection)),
                ],
            ),
        )?;
        if let Some(Json::String(page)) = context.get("page") {
            let page = proposal_stage(
                "transaction-context",
                Page::from_file(page).ok_or_else(|| Failure::new(FailureKind::InvalidProposal)),
            )?;
            commands.push(editor::command_value(&Command::Open(page)));
        }
        let selection = match context.get("selection") {
            Some(Json::String(selection)) => Some(proposal_stage(
                "transaction-context",
                ThingRef::from_identity(selection).ok_or_else(|| Failure::new(FailureKind::InvalidProposal)),
            )?),
            _ => None,
        };
        commands.push(editor::command_value(&Command::Select(selection)));
        let Value::List(items) = &transaction.commands else {
            return proposal_stage("transaction-codec", Err(Failure::new(FailureKind::InvalidProposal)));
        };
        commands.extend(items.iter().cloned());
        let revision = proposal_stage(
            "transaction-revision",
            replay.revision().ok_or_else(|| Failure::new(FailureKind::InvalidProposal)),
        )?;
        proposal_stage(
            "transaction-replay",
            call(
                &mut replay,
                "apply",
                vec![
                    ("expected_revision", text(&revision)),
                    (
                        "commands",
                        proposal_stage(
                            "transaction-codec",
                            encoded
                                .get("commands")
                                .cloned()
                                .ok_or_else(|| Failure::new(FailureKind::InvalidProposal)),
                        )?,
                    ),
                    ("atomic", Json::Bool(transaction.atomic)),
                    ("page", optional(&transaction.page)),
                    ("selection", optional(&transaction.selection)),
                ],
            ),
        )?;
        replay.take_applied_transaction();
    }
    if !same_snapshot(
        &proposal_stage("transaction-inspect", call(&mut replay, "inspect", Vec::new()))?,
        &candidate,
    ) {
        return proposal_stage("transaction-mismatch", Err(Failure::new(FailureKind::InvalidProposal)));
    }
    let transaction = CommandTransaction {
        commands: Value::list(commands),
        page: request.page.clone(),
        selection: request.selection.clone(),
        atomic: true,
    };
    let encoded = proposal_stage(
        "atomic-codec",
        transaction.to_json().map_err(|_| Failure::new(FailureKind::InvalidProposal)),
    )?;
    let mut atomic = proposal_stage("atomic-open", open(request))?;
    let revision = proposal_stage(
        "atomic-revision",
        atomic.revision().ok_or_else(|| Failure::new(FailureKind::InvalidProposal)),
    )?;
    let applied = proposal_stage(
        "atomic-replay",
        call(
            &mut atomic,
            "apply",
            vec![
                ("expected_revision", text(&revision)),
                (
                    "commands",
                    proposal_stage(
                        "atomic-codec",
                        encoded
                            .get("commands")
                            .cloned()
                            .ok_or_else(|| Failure::new(FailureKind::InvalidProposal)),
                    )?,
                ),
                ("page", optional(&request.page)),
                ("selection", optional(&request.selection)),
            ],
        ),
    )?;
    if !same_snapshot(&applied, &candidate) {
        return proposal_stage("atomic-mismatch", Err(Failure::new(FailureKind::InvalidProposal)));
    }
    // Files are references: separately opening identical bytes creates another
    // file. Compare the authored values on an atomic replay of the same origin,
    // retaining its file identities. The independent JSON replay above still
    // verifies canonical bytes, MIME metadata and effective editor context.
    let selection = request.selection.as_deref().map(Value::text);
    let page = request.page.as_deref().map(Value::text);
    let (typed, _) = proposal_stage(
        "same-origin-typed-replay",
        editor::run_commands(initial_document, &transaction.commands, selection.as_ref(), page.as_ref())
            .map_err(|_| Failure::new(FailureKind::InvalidProposal)),
    )?;
    let Value::Record(typed) = typed else {
        return proposal_stage("same-origin-typed-outcome", Err(Failure::new(FailureKind::InvalidProposal)));
    };
    let same_context =
        ["page", "selection"].iter().all(|field| match (typed.get(field), candidate.get(field)) {
            (Some(Value::Text(a)), Some(Json::String(b))) => a.as_ref() == b.as_str(),
            (Some(Value::None), Some(Json::Null)) => true,
            _ => false,
        });
    if typed.get("refusal") != Some(&Value::None)
        || !same_context
        || !typed.get("document").zip(generated.document()).is_some_and(|(a, b)| a.same(b))
    {
        return proposal_stage("same-origin-typed-mismatch", Err(Failure::new(FailureKind::InvalidProposal)));
    }
    let mut result = Proposal {
        expected_live_revision: request.live_revision.clone(),
        commands: proposal_stage(
            "proposal-codec",
            encoded.get("commands").cloned().ok_or_else(|| Failure::new(FailureKind::InvalidProposal)),
        )?,
        command_inputs: Json::Array(Vec::new()),
        page: request.page.clone(),
        selection: request.selection.clone(),
        preview: candidate,
    };
    let input_budget = budget
        .checked_sub(result.retained_bytes())
        .and_then(|left| left.checked_add(2))
        .ok_or_else(|| Failure::new(FailureKind::ResourceLimit))?;
    result.command_inputs =
        proposal_stage("command-inputs", command_inputs_limited(&transaction, input_budget))?;
    if result.retained_bytes() > budget {
        return Err(Failure::new(FailureKind::ResourceLimit));
    }
    Ok(result)
}

fn proposal_stage<T>(stage: &'static str, result: Result<T, Failure>) -> Result<T, Failure> {
    if result.as_ref().is_err_and(|error| error.kind == FailureKind::InvalidProposal) {
        use std::io::Write;
        let _ = writeln!(std::io::stderr().lock(), "Desen AI proposal rejected: {stage}");
    }
    result
}

#[cfg(test)]
pub(super) fn command_inputs(transaction: &CommandTransaction) -> Result<Json, Failure> {
    command_inputs_limited(transaction, usize::MAX)
}

fn command_inputs_limited(transaction: &CommandTransaction, budget: usize) -> Result<Json, Failure> {
    let encoded = transaction.to_json().map_err(|_| Failure::new(FailureKind::InvalidProposal))?;
    command_json_inputs_limited(
        encoded.get("commands").ok_or_else(|| Failure::new(FailureKind::InvalidProposal))?,
        budget,
    )
}

pub(super) fn command_json_inputs_limited(commands: &Json, budget: usize) -> Result<Json, Failure> {
    let Json::Array(commands) = commands else {
        return Err(Failure::new(FailureKind::InvalidProposal));
    };
    let mut out = Vec::new();
    let mut bytes = 2usize;
    for command in commands {
        let mut fields = ["op", "target", "placement", "kind", "name", "x", "y"]
            .iter()
            .map(|name| (name.to_string(), command.get(name).cloned().unwrap_or(Json::Null)))
            .collect::<Vec<_>>();
        let (value_source, value_kind) = match command.get("value") {
            Some(value) if value.get("$type").is_some() => {
                (value.get("$type").cloned().unwrap_or(Json::Null), text("type"))
            }
            Some(value) if value.get("$desen").is_some() => {
                (value.get("$desen").cloned().unwrap_or(Json::Null), text("value"))
            }
            _ => (Json::Null, Json::Null),
        };
        let value_key = match command.get("target") {
            Some(Json::String(target)) => {
                editor::LineRef::from_identity(target).map(|line| text(&line.key)).unwrap_or(Json::Null)
            }
            _ => Json::Null,
        };
        let type_source = command
            .get("type")
            .and_then(|value| value.get("$type").or_else(|| value.get("$desen")))
            .cloned()
            .unwrap_or(Json::Null);
        fields.extend([
            ("value-source".into(), value_source),
            ("value-kind".into(), value_kind),
            ("value-key".into(), value_key),
            ("type-source".into(), type_source),
        ]);
        let value = Json::Object(fields);
        bytes = bytes.saturating_add(usize::from(!out.is_empty())).saturating_add(value.to_text().len());
        if bytes > budget {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        out.push(value);
    }
    Ok(Json::Array(out))
}

fn same_snapshot(a: &Json, b: &Json) -> bool {
    ["files", "page", "selection"].iter().all(|field| a.get(field) == b.get(field))
}

fn text(value: &str) -> Json {
    Json::String(value.into())
}
fn optional(value: &Option<String>) -> Json {
    value.as_deref().map_or(Json::Null, text)
}

fn model_snapshot(snapshot: &Json) -> Json {
    let mut snapshot = snapshot.clone();
    if let Json::Object(fields) = &mut snapshot
        && let Some((_, Json::Object(files))) = fields.iter_mut().find(|(name, _)| name == "files")
    {
        files.retain(|(path, _)| !path.split('/').any(|part| part.starts_with('.')));
    }
    snapshot
}

fn model_response(mut response: Json) -> Json {
    if let Json::Object(envelope) = &mut response {
        for (name, value) in envelope {
            if name == "result" {
                *value = model_snapshot(value);
                if let Json::Object(fields) = value
                    && let Some((_, snapshot)) = fields.iter_mut().find(|(name, _)| name == "snapshot")
                {
                    *snapshot = model_snapshot(snapshot);
                }
            } else if name == "error"
                && let Json::Object(fields) = value
                && let Some((_, draft)) = fields.iter_mut().find(|(name, _)| name == "draft")
            {
                *draft = model_snapshot(draft);
            }
        }
    }
    response
}
