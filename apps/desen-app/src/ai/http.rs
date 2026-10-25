//! The authenticated App binding boundary. Provider adapters are supplied by
//! the host; this boundary never fabricates an account or subscription session.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, atomic::AtomicBool};
use std::time::{Duration, Instant};

use desen_core::authoring::{ScopeMode, WorkScope};
use desen_core::base::{base64, json::Json};

use super::{Failure, FailureKind, Jobs, Limits, Phase, Provider, Scope, Start, Status, Transport};
use crate::http::{Reply, Request};

#[derive(Debug, Clone, Copy)]
pub enum Availability {
    Ready,
    Unconfigured,
    ApprovalRequired,
}

#[derive(Debug, Clone)]
pub struct ProviderStatus {
    pub provider: Provider,
    pub availability: Availability,
}

#[derive(Debug, Clone)]
pub struct Model {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct Connection {
    pub id: String,
    pub label: String,
    pub provider: Provider,
    pub models: Vec<Model>,
    /// Keep completed disconnects visible while another provider is still
    /// discovering its catalog. This host-only guard is never serialized.
    pub revoked: Option<Arc<AtomicBool>>,
}

/// The host resolves protected, account-owned connections. Neither a connection
/// ID nor a client-supplied model is authority to use a different account.
pub trait Factory: Send + Sync {
    fn providers(&self, account: &str) -> Result<Vec<ProviderStatus>, Failure>;
    /// Refresh actual account-owned quota windows without starting a generation.
    fn quotas(&self, _context: &super::accounts::AuthContext) -> Result<Vec<super::quota::Account>, Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }
    /// Actual account-owned connections and their currently available models.
    /// This discovery response is never authority to start a generation; the
    /// transport must still authorize its connection and model before use.
    fn connections(&self, _account: &str) -> Result<Vec<Connection>, Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }
    fn transport(&self, account: &str, connection: &str) -> Result<Box<dyn Transport + Send>, Failure>;
    fn begin_login(
        &self,
        _context: super::accounts::AuthContext,
        _provider: Provider,
    ) -> Result<super::accounts::Login, Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }
    fn login_status(
        &self,
        _context: &super::accounts::AuthContext,
        _id: &str,
    ) -> Result<super::accounts::Login, Failure> {
        Err(Failure::new(FailureKind::Missing))
    }
    fn cancel_login(&self, _context: &super::accounts::AuthContext, _id: &str) -> Result<(), Failure> {
        Err(Failure::new(FailureKind::Missing))
    }
    fn disconnect(
        &self,
        _account: &str,
        _connection: &str,
    ) -> Result<super::accounts::Disconnection, Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }
    fn callback_path(&self) -> Option<String> {
        None
    }
    fn complete_login(&self, _query: &str) -> Result<(), Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }
}

/// Host policy for ephemeral editor contexts. No hidden lease duration or
/// context quota is selected by the service.
#[derive(Debug, Clone, Copy)]
pub struct EditorLimits {
    pub contexts: usize,
    pub contexts_per_session: usize,
    pub lease: Duration,
}

#[derive(Clone)]
pub struct Backend {
    jobs: Jobs,
    editors: super::lease::Editors,
    factory: Arc<dyn Factory>,
}

impl Backend {
    pub fn new(limits: Limits, editors: EditorLimits, factory: Arc<dyn Factory>) -> Result<Self, Failure> {
        Ok(Self { jobs: Jobs::new(limits)?, editors: super::lease::Editors::new(editors)?, factory })
    }

    pub(crate) fn with_usage_root(mut self, root: std::path::PathBuf) -> Self {
        self.jobs.usage = Some(Arc::new(super::usage::Store::new(root)));
        self
    }

    pub(crate) fn cancel_session(&self, account: &str, session: &str) {
        // Revocation is already signalled by Auth even if the job metadata
        // mutex is unavailable. This also wakes adapters using the job signal.
        let _ = self.editors.cancel_session(account, session);
        let _ = self.jobs.cancel_session(account, session);
    }

    pub(crate) fn handle(
        &self,
        account: &str,
        session: &str,
        cancelled: Arc<AtomicBool>,
        deadline: Instant,
        request: &Request,
        path: &str,
    ) -> Result<Reply, Reply> {
        Scope::require_auth(&cancelled, deadline).map_err(failure_reply)?;
        if path == "/ai/usage" {
            crate::method(request, "GET")?;
            let store = self
                .jobs
                .usage
                .as_ref()
                .ok_or_else(|| failure_reply(Failure::new(FailureKind::Unavailable)))?;
            let overview = store.overview(account).map_err(failure_reply)?;
            let context = super::accounts::AuthContext {
                account: account.into(),
                session: session.into(),
                cancelled: cancelled.clone(),
                deadline,
            };
            let accounts = self.factory.quotas(&context).unwrap_or_else(super::quota::failed);
            Scope::require_auth(&cancelled, deadline).map_err(failure_reply)?;
            let quotas = super::quota::json(accounts, self.jobs.limits.bytes)
                .or_else(|failure| super::quota::json(super::quota::failed(failure), self.jobs.limits.bytes))
                .map_err(failure_reply)?;
            let Json::Object(mut fields) = overview else {
                return Err(failure_reply(Failure::new(FailureKind::Unavailable)));
            };
            fields.push(("quotas".into(), quotas));
            let overview = Json::Object(fields);
            if overview.to_text().len() > self.jobs.limits.bytes {
                return Err(failure_reply(Failure::new(FailureKind::ResourceLimit)));
            }
            return Ok(Reply::json(200, overview));
        }
        if path == "/ai/auth" || path.starts_with("/ai/auth/") || path.starts_with("/ai/connections/") {
            return self.handle_accounts(
                super::accounts::AuthContext {
                    account: account.into(),
                    session: session.into(),
                    cancelled,
                    deadline,
                },
                request,
                path,
            );
        }
        if path == "/ai/editors" {
            crate::method(request, "POST")?;
            empty_body(request)?;
            let (scope, ms) =
                self.editors.open(account, session, cancelled, deadline).map_err(failure_reply)?;
            return Ok(Reply::json(201, editor_json(&scope, ms)));
        }
        if let Some(parts) = path.strip_prefix("/ai/editors/").map(|path| path.split('/').collect::<Vec<_>>())
        {
            crate::method(request, "POST")?;
            empty_body(request)?;
            return match parts.as_slice() {
                [id, "renew"] => {
                    let (scope, ms) = self.editors.renew(account, session, id).map_err(failure_reply)?;
                    Ok(Reply::json(200, editor_json(&scope, ms)))
                }
                [id, "close"] => {
                    if let Some(scope) = self.editors.close(account, session, id).map_err(failure_reply)? {
                        self.jobs.cancel_editor(&scope).map_err(failure_reply)?;
                    }
                    Ok(Reply::empty(204))
                }
                _ => Err(Reply::error(404, "unknown AI endpoint")),
            };
        }
        if path == "/ai/connections" {
            crate::method(request, "GET")?;
            let connections = self.factory.connections(account).map_err(failure_reply)?;
            Scope::require_auth(&cancelled, deadline).map_err(failure_reply)?;
            let catalog = connections_json(connections, self.jobs.limits.bytes).map_err(failure_reply)?;
            return Ok(Reply::json(200, catalog));
        }
        if path == "/ai/providers" {
            crate::method(request, "GET")?;
            let providers = self.factory.providers(account).map_err(failure_reply)?;
            Scope::require_auth(&cancelled, deadline).map_err(failure_reply)?;
            return Ok(Reply::json(
                200,
                Json::Array(
                    providers
                        .into_iter()
                        .map(|provider| {
                            object(vec![
                                ("id", text(provider_name(provider.provider))),
                                (
                                    "availability",
                                    text(match provider.availability {
                                        Availability::Ready => "ready",
                                        Availability::Unconfigured => "unconfigured",
                                        Availability::ApprovalRequired => "provider-approval-required",
                                    }),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ));
        }
        if path == "/ai/designs" {
            crate::method(request, "POST")?;
            let input = crate::body(
                request,
                &["editor", "connection", "model", "prompt", "revision", "files"],
                &["page", "selection", "mode", "roots"],
            )?;
            let scope = self
                .editors
                .resolve(account, session, crate::text(&input, "editor")?)
                .map_err(failure_reply)?;
            let start = Start {
                connection: crate::text(&input, "connection")?.into(),
                model: crate::text(&input, "model")?.into(),
                prompt: crate::text(&input, "prompt")?.into(),
                live_revision: crate::text(&input, "revision")?.into(),
                files: authoring_files(input.get("files").unwrap_or(&Json::Null))?,
                page: crate::optional_text(&input, "page")?.map(str::to_owned),
                selection: crate::optional_text(&input, "selection")?.map(str::to_owned),
                scope: work_scope(&input)?,
                live: request.headers.get("prefer").is_some_and(|value| {
                    value.split(',').any(|token| token.trim().eq_ignore_ascii_case("desen-checkpoints"))
                }),
            };
            let connection = start.connection.clone();
            let revision = start.live_revision.clone();
            // Reserve before adapter construction as well as authorization. The
            // RAII reservation remains counted if either provider call blocks.
            let admission = self.jobs.prepare(&scope, start).map_err(failure_reply)?;
            let mut transport = self.factory.transport(account, &connection).map_err(failure_reply)?;
            let status = admission.start(transport.as_mut()).map_err(failure_reply)?;
            let jobs = self.jobs.clone();
            let id = status.id.clone();
            let worker_scope = scope.clone();
            if std::thread::Builder::new()
                .name("desen-ai-design".into())
                .spawn(move || {
                    // The job records its bounded, safe terminal failure. The
                    // provider conversation never owns a project store handle.
                    let _ = jobs.run(&worker_scope, &id, &revision, transport.as_mut());
                })
                .is_err()
            {
                let _ = self.jobs.cancel(&scope, &status.id);
                let _ = self.jobs.remove(&scope, &status.id);
                return Err(Reply::error(503, "AI worker is unavailable"));
            }
            return Ok(Reply::json(201, status_json(status)));
        }
        let parts = path.strip_prefix("/ai/designs/").map(|path| path.split('/').collect::<Vec<_>>());
        match parts.as_deref() {
            Some([id, "status"]) => {
                crate::method(request, "POST")?;
                let input = crate::body(request, &["editor", "revision"], &["applied"])?;
                let scope = self
                    .editors
                    .resolve(account, session, crate::text(&input, "editor")?)
                    .map_err(failure_reply)?;
                let status = self
                    .jobs
                    .status_cursor(
                        &scope,
                        id,
                        crate::text(&input, "revision")?,
                        optional_sequence(&input, "applied")?,
                    )
                    .map_err(failure_reply)?;
                Ok(Reply::json(200, status_json(status)))
            }
            Some([id, "applied"]) => {
                crate::method(request, "POST")?;
                let input = crate::body(
                    request,
                    &["editor", "sequence", "expected_revision", "revision", "files"],
                    &[],
                )?;
                let scope = self
                    .editors
                    .resolve(account, session, crate::text(&input, "editor")?)
                    .map_err(failure_reply)?;
                let files = crate::decode_files(input.get("files").unwrap_or(&Json::Null))?;
                let status = self
                    .jobs
                    .applied(
                        &scope,
                        id,
                        optional_sequence(&input, "sequence")?,
                        crate::text(&input, "expected_revision")?,
                        crate::text(&input, "revision")?,
                        &files,
                    )
                    .map_err(failure_reply)?;
                Ok(Reply::json(200, status_json(status)))
            }
            Some([id, "cancel"]) => {
                crate::method(request, "POST")?;
                let input = crate::body(request, &["editor"], &[])?;
                let scope = self
                    .editors
                    .resolve(account, session, crate::text(&input, "editor")?)
                    .map_err(failure_reply)?;
                self.jobs
                    .cancel(&scope, id)
                    .map(|status| Reply::json(200, status_json(status)))
                    .map_err(failure_reply)
            }
            Some([id, "release"]) => {
                crate::method(request, "POST")?;
                let input = crate::body(request, &["editor"], &[])?;
                let scope = self
                    .editors
                    .resolve(account, session, crate::text(&input, "editor")?)
                    .map_err(failure_reply)?;
                self.jobs.remove(&scope, id).map_err(failure_reply)?;
                Ok(Reply::empty(204))
            }
            _ => Err(Reply::error(404, "unknown AI endpoint")),
        }
    }
}

impl Backend {
    pub(crate) fn callback_path(&self) -> Option<String> {
        self.factory.callback_path()
    }

    pub(crate) fn complete_login(&self, query: &str) -> Result<(), Failure> {
        self.factory.complete_login(query)
    }

    fn handle_accounts(
        &self,
        context: super::accounts::AuthContext,
        request: &Request,
        path: &str,
    ) -> Result<Reply, Reply> {
        crate::method(request, "POST")?;
        if path == "/ai/auth" {
            let input = crate::body(request, &["provider"], &[])?;
            let provider = match crate::text(&input, "provider")? {
                "chatgpt" => Provider::ChatGpt,
                "claude" => Provider::Claude,
                _ => return Err(Reply::error(400, "unknown AI provider")),
            };
            let login = self.factory.begin_login(context.clone(), provider).map_err(failure_reply)?;
            context.require_active().map_err(failure_reply)?;
            return Ok(Reply::json(201, login_json(login)));
        }
        if let Some(parts) = path.strip_prefix("/ai/auth/").map(|s| s.split('/').collect::<Vec<_>>()) {
            empty_body(request)?;
            return match parts.as_slice() {
                [id, "status"] => {
                    let login = self.factory.login_status(&context, id).map_err(failure_reply)?;
                    context.require_active().map_err(failure_reply)?;
                    Ok(Reply::json(200, login_json(login)))
                }
                [id, "cancel"] => {
                    self.factory.cancel_login(&context, id).map_err(failure_reply)?;
                    Ok(Reply::empty(204))
                }
                _ => Err(Reply::error(404, "unknown AI account endpoint")),
            };
        }
        if let Some(parts) = path.strip_prefix("/ai/connections/").map(|s| s.split('/').collect::<Vec<_>>()) {
            empty_body(request)?;
            if let [id, "disconnect"] = parts.as_slice() {
                // Stop both the provider credential and every in-flight job for
                // this verified owner. No editor scope is invented for logout.
                self.jobs.disconnect_account(&context.account, id).map_err(failure_reply)?;
                let result = self.factory.disconnect(&context.account, id).map_err(failure_reply)?;
                context.require_active().map_err(failure_reply)?;
                return Ok(Reply::json(
                    200,
                    object(vec![("remote-confirmed", Json::Bool(result.remote_confirmed))]),
                ));
            }
        }
        Err(Reply::error(404, "unknown AI account endpoint"))
    }
}

fn login_json(login: super::accounts::Login) -> Json {
    use super::accounts::LoginPhase;
    object(vec![
        ("id", text(&login.id)),
        ("provider", text(provider_name(login.provider))),
        (
            "phase",
            text(match login.phase {
                LoginPhase::Pending => "pending",
                LoginPhase::Connected => "connected",
                LoginPhase::Cancelled => "cancelled",
                LoginPhase::Failed => "failed",
            }),
        ),
        ("authorization-url", login.authorization_url.as_deref().map_or(Json::Null, text)),
        ("user-code", login.user_code.as_deref().map_or(Json::Null, text)),
        ("connection", login.connection.as_deref().map_or(Json::Null, text)),
        ("failure", login.failure.map_or(Json::Null, failure_json)),
    ])
}

/// The work scope of a design start: `mode` (`new`, `existing` or
/// `selection`; `existing`, the whole package, when absent) and its `roots`,
/// read by core's own scope reader with its defaults and refusals.
fn work_scope(input: &Json) -> Result<WorkScope, Reply> {
    let mode = match crate::optional_text(input, "mode")? {
        None => ScopeMode::Existing,
        Some(label) => ScopeMode::ALL
            .into_iter()
            .find(|mode| mode.label() == label)
            .ok_or_else(|| Reply::error(400, "mode must be new, existing or selection"))?,
    };
    let roots = match input.get("roots") {
        None | Some(Json::Null) => Vec::new(),
        Some(Json::Array(roots)) => roots
            .iter()
            .map(|root| match root {
                Json::String(root) => Ok(root.clone()),
                _ => Err(Reply::error(400, "roots must be text")),
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(Reply::error(400, "roots must be a list of text")),
    };
    desen_agent::context::scope(mode, roots).map_err(|_| Reply::error(400, "invalid work scope"))
}

/// Reuse the App's bounded PackageFiles decoder, while preserving the supplied
/// file kind and MIME metadata for the general authoring protocol.
fn authoring_files(input: &Json) -> Result<Json, Reply> {
    let decoded = crate::decode_files(input)?;
    let metadata: BTreeMap<_, _> =
        crate::file_entries(input)?.into_iter().map(|(path, value)| (path.as_str(), value)).collect();
    Ok(Json::Object(
        decoded
            .into_iter()
            .map(|(path, bytes)| {
                let value = match metadata.get(path.as_str()) {
                    Some(Json::String(source)) => text(source),
                    Some(file) => object(vec![
                        ("base64", text(&base64::encode(&bytes))),
                        (
                            "mime",
                            file.get("type").cloned().unwrap_or_else(|| text("application/octet-stream")),
                        ),
                    ]),
                    None => Json::Null,
                };
                (path, value)
            })
            .collect(),
    ))
}

fn empty_body(request: &Request) -> Result<(), Reply> {
    if request.body.is_empty() { Ok(()) } else { crate::body(request, &[], &[]).map(|_| ()) }
}

fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::ChatGpt => "chatgpt",
        Provider::Claude => "claude",
    }
}

pub(super) fn connections_json(connections: Vec<Connection>, budget: usize) -> Result<Json, Failure> {
    let mut bytes = 2usize;
    if bytes > budget || connections.len() > budget {
        return Err(Failure::new(FailureKind::ResourceLimit));
    }
    let mut ids = BTreeSet::new();
    let mut encoded = Vec::new();
    for connection in connections {
        if connection.revoked.as_ref().is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Acquire)) {
            continue;
        }
        for value in [&connection.id, &connection.label] {
            catalog_text(value, budget)?;
        }
        if !ids.insert(connection.id.clone()) {
            return Err(Failure::new(FailureKind::Unavailable));
        }
        let mut connection_bytes = super::fields_bytes(&[
            ("id", super::string_bytes(&connection.id)),
            ("label", super::string_bytes(&connection.label)),
            ("provider", super::string_bytes(provider_name(connection.provider))),
            ("models", 2),
        ]);
        let prefix = bytes.saturating_add(usize::from(!encoded.is_empty()));
        if prefix.saturating_add(connection_bytes) > budget || connection.models.len() > budget {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        let mut model_ids = BTreeSet::new();
        let mut models = Vec::new();
        for model in connection.models {
            for value in [&model.id, &model.label] {
                catalog_text(value, budget)?;
            }
            if !model_ids.insert(model.id.clone()) {
                return Err(Failure::new(FailureKind::Unavailable));
            }
            let fields = object(vec![("id", text(&model.id)), ("label", text(&model.label))]);
            connection_bytes = connection_bytes
                .saturating_add(usize::from(!models.is_empty()))
                .saturating_add(fields.to_text().len());
            if prefix.saturating_add(connection_bytes) > budget {
                return Err(Failure::new(FailureKind::ResourceLimit));
            }
            models.push(fields);
        }
        bytes = prefix.saturating_add(connection_bytes);
        encoded.push(object(vec![
            ("id", text(&connection.id)),
            ("label", text(&connection.label)),
            ("provider", text(provider_name(connection.provider))),
            ("models", Json::Array(models)),
        ]));
    }
    Ok(Json::Array(encoded))
}

fn catalog_text(value: &str, budget: usize) -> Result<(), Failure> {
    if value.len() > budget {
        return Err(Failure::new(FailureKind::ResourceLimit));
    }
    if value.trim().is_empty() || value.chars().any(char::is_control) {
        return Err(Failure::new(FailureKind::Unavailable));
    }
    Ok(())
}

fn editor_json(scope: &Scope, milliseconds: u64) -> Json {
    object(vec![("id", text(&scope.editor)), ("lease-ms", Json::Number(milliseconds as f64))])
}

#[cfg(test)]
pub(crate) fn test_status_json(status: Status) -> Json {
    status_json(status)
}

fn status_json(status: Status) -> Json {
    let proposal = status.proposal.map_or(Json::Null, |proposal| {
        object(vec![
            ("revision", text(&proposal.expected_live_revision)),
            ("commands", proposal.command_inputs),
            ("page", proposal.page.as_deref().map_or(Json::Null, text)),
            ("selection", proposal.selection.as_deref().map_or(Json::Null, text)),
            ("preview", proposal.preview),
        ])
    });
    object(vec![
        ("id", text(&status.id)),
        ("editor", text(&status.editor)),
        ("revision", text(&status.revision)),
        ("applied", Json::Number(status.applied as f64)),
        ("acknowledged", Json::Number(status.acknowledged as f64)),
        (
            "phase",
            text(match status.phase {
                Phase::Queued => "queued",
                Phase::Running => "running",
                Phase::Completed => "completed",
                Phase::Cancelled => "cancelled",
                Phase::Stale => "stale",
                Phase::Failed => "failed",
            }),
        ),
        ("usage", status.usage.as_ref().map(super::usage::Snapshot::json).unwrap_or(Json::Null)),
        ("progress", status.progress.as_deref().map_or(Json::Null, text)),
        (
            "checkpoint",
            if matches!(status.phase, Phase::Cancelled | Phase::Stale) {
                Json::Null
            } else {
                status.checkpoint.as_ref().map_or(Json::Null, super::Checkpoint::json)
            },
        ),
        ("transcript", Json::Array(status.transcript.iter().map(super::Transcript::json).collect())),
        ("proposal", proposal),
        ("failure", status.failure.map_or(Json::Null, failure_json)),
    ])
}

pub(super) fn failure_json(failure: Failure) -> Json {
    object(vec![
        ("kind", text(failure_name(failure.kind))),
        ("http-status", failure.http_status.map_or(Json::Null, |value| Json::Number(f64::from(value)))),
        ("provider-code", failure.provider_code.as_deref().map_or(Json::Null, text)),
        ("request-id", failure.request_id.as_deref().map_or(Json::Null, text)),
    ])
}

pub(super) fn failure_reply(failure: Failure) -> Reply {
    let status = match failure.kind {
        FailureKind::InvalidRequest => 400,
        FailureKind::InvalidState | FailureKind::StaleRevision => 409,
        FailureKind::Missing => 404,
        FailureKind::ResourceLimit => 413,
        FailureKind::Quota => 429,
        FailureKind::Permission => 403,
        FailureKind::Reauthentication => 401,
        FailureKind::Timeout => 504,
        FailureKind::InterruptedStream
        | FailureKind::ProviderFailure
        | FailureKind::UnexpectedContentType
        | FailureKind::MalformedResponse
        | FailureKind::IncompleteResponse
        | FailureKind::InvalidProposal
        | FailureKind::Network => 502,
        FailureKind::ApprovalRequired
        | FailureKind::Unconfigured
        | FailureKind::ModelUnavailable
        | FailureKind::Unavailable => 503,
    };
    Reply::json(status, failure_json(failure))
}

fn failure_name(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::ApprovalRequired => "provider-approval-required",
        FailureKind::Unconfigured => "unconfigured",
        FailureKind::Quota => "quota",
        FailureKind::Permission => "permission",
        FailureKind::Reauthentication => "reauthentication",
        FailureKind::Timeout => "timeout",
        FailureKind::ModelUnavailable => "model-unavailable",
        FailureKind::InterruptedStream => "interrupted-stream",
        FailureKind::ProviderFailure => "provider-failure",
        FailureKind::UnexpectedContentType => "unexpected-content-type",
        FailureKind::MalformedResponse => "malformed-response",
        FailureKind::IncompleteResponse => "incomplete-response",
        FailureKind::Network => "network",
        FailureKind::InvalidRequest => "invalid-request",
        FailureKind::InvalidState => "invalid-state",
        FailureKind::InvalidProposal => "invalid-proposal",
        FailureKind::ResourceLimit => "resource-limit",
        FailureKind::StaleRevision => "stale-revision",
        FailureKind::Missing => "missing",
        FailureKind::Unavailable => "unavailable",
    }
}

fn text(value: &str) -> Json {
    Json::String(value.into())
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(name, value)| (name.into(), value)).collect())
}

fn optional_sequence(input: &Json, name: &str) -> Result<usize, Reply> {
    match input.get(name) {
        None => Ok(0),
        Some(Json::Number(n)) if *n >= 0.0 && *n <= 9_007_199_254_740_991.0 && n.fract() == 0.0 => {
            Ok(*n as usize)
        }
        _ => Err(Reply::error(400, "checkpoint cursor must be a nonnegative integer")),
    }
}

impl Backend {
    pub(crate) fn checkpoint_save(
        &self,
        account: &str,
        session: &str,
        input: &Json,
        project: &str,
        expected: &str,
        files: &crate::Files,
    ) -> Result<super::live::SaveClaim, Reply> {
        let Json::Object(fields) = input else {
            return Err(Reply::error(400, "checkpoint must be an object"));
        };
        let names = ["editor", "job", "sequence", "revision"];
        if fields.len() != names.len()
            || names.iter().any(|name| fields.iter().filter(|(key, _)| key == name).count() != 1)
        {
            return Err(Reply::error(400, "checkpoint requires editor, job, sequence and revision"));
        }
        let scope =
            self.editors.resolve(account, session, crate::text(input, "editor")?).map_err(failure_reply)?;
        self.jobs
            .claim_save(
                (&scope, crate::text(input, "job")?),
                project,
                expected,
                optional_sequence(input, "sequence")?,
                crate::text(input, "revision")?,
                files,
            )
            .map_err(failure_reply)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    fn connection() -> Connection {
        Connection {
            revoked: None,
            id: "connection".into(),
            label: "Subscription \"one\"".into(),
            provider: Provider::Claude,
            models: vec![Model { id: "model".into(), label: "Model \\ name".into() }],
        }
    }

    #[test]
    fn connection_catalog_budget_counts_the_exact_encoded_representation() {
        let catalog = connections_json(vec![connection()], usize::MAX).unwrap();
        let bytes = catalog.to_text().len();
        assert_eq!(connections_json(vec![connection()], bytes).unwrap(), catalog);
        assert_eq!(
            connections_json(vec![connection()], bytes - 1).unwrap_err().kind,
            FailureKind::ResourceLimit
        );
        let Json::Array(entries) = catalog else { panic!("connections list") };
        assert_eq!(entries[0].get("provider"), Some(&text("claude")));
        assert_eq!(connections_json(Vec::new(), 2).unwrap(), Json::Array(Vec::new()));
        assert_eq!(connections_json(Vec::new(), 1).unwrap_err().kind, FailureKind::ResourceLimit);
    }

    #[test]
    fn malformed_catalog_ids_labels_and_duplicates_fail_without_a_partial_catalog() {
        let mut malformed = Vec::new();
        for value in ["", " ", "id\n"] {
            let mut invalid = connection();
            invalid.id = value.into();
            malformed.push(vec![invalid]);
            let mut invalid = connection();
            invalid.models[0].id = value.into();
            malformed.push(vec![invalid]);
            let mut invalid = connection();
            invalid.label = value.into();
            malformed.push(vec![invalid]);
            let mut invalid = connection();
            invalid.models[0].label = value.into();
            malformed.push(vec![invalid]);
        }
        malformed.push(vec![connection(), connection()]);
        let mut duplicate_model = connection();
        duplicate_model.models.push(duplicate_model.models[0].clone());
        malformed.push(vec![duplicate_model]);
        for catalog in malformed {
            assert_eq!(connections_json(catalog, 4 << 10).unwrap_err().kind, FailureKind::Unavailable);
        }
        let mut second = connection();
        second.id = "second-connection".into();
        assert!(
            connections_json(vec![connection(), second], 4 << 10).is_ok(),
            "the same model can be offered by different account connections"
        );
        let mut empty_models = connection();
        empty_models.models.clear();
        assert!(connections_json(vec![empty_models], 4 << 10).is_ok());
    }

    #[test]
    fn flat_file_names_do_not_select_another_files_metadata() {
        let names = ["source", "name", "assets", "type", "data"];
        let mut entries =
            vec![("package.dsn".into(), text("desen 1\n")), ("pages/home.dsn".into(), text("page home\n"))];
        for (index, name) in names.iter().enumerate() {
            entries.push((
                (*name).into(),
                object(vec![
                    ("name", text(&format!("file-{name}"))),
                    ("type", text(&format!("application/{name}"))),
                    ("data", text(&base64::encode(&[0, 255, index as u8]))),
                ]),
            ));
        }
        let converted = authoring_files(&Json::Object(entries)).unwrap();
        assert_eq!(converted.get("package.dsn"), Some(&text("desen 1\n")));
        assert_eq!(converted.get("pages/home.dsn"), Some(&text("page home\n")));
        for (index, name) in names.iter().enumerate() {
            let file = converted.get(name).unwrap();
            assert_eq!(file.get("mime"), Some(&text(&format!("application/{name}"))));
            let Some(Json::String(encoded)) = file.get("base64") else { panic!("binary file") };
            assert_eq!(base64::decode(encoded).unwrap(), [0, 255, index as u8]);
        }
    }
}
