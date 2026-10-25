use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

use desen_core::base::json::Json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    ChatGpt,
    Claude,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    ApprovalRequired,
    Unconfigured,
    Quota,
    Permission,
    Reauthentication,
    Timeout,
    ModelUnavailable,
    InterruptedStream,
    ProviderFailure,
    UnexpectedContentType,
    MalformedResponse,
    IncompleteResponse,
    Network,
    InvalidRequest,
    InvalidState,
    InvalidProposal,
    ResourceLimit,
    StaleRevision,
    Missing,
    Unavailable,
}

/// Safe provider metadata only. Adapters must map errors to these fields rather
/// than retaining raw response bodies, OAuth tokens or request authorization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub kind: FailureKind,
    pub http_status: Option<u16>,
    pub provider_code: Option<String>,
    pub request_id: Option<String>,
}

impl Failure {
    pub fn new(kind: FailureKind) -> Self {
        Self { kind, http_status: None, provider_code: None, request_id: None }
    }
}

pub struct Generation<'a> {
    /// Routing metadata is separate from the prompt/model context. Secrets are
    /// resolved by the adapter's protected account connection store.
    pub account: &'a str,
    pub connection: &'a str,
    pub model: &'a str,
    pub prompt: &'a str,
    pub snapshot: &'a Json,
    /// The same host-selected scope with which the private Session opened.
    pub scope: desen_core::authoring::WorkScope,
    /// The real private authoring Session revision for tool requests; distinct
    /// from the live editor revision that guards the eventual human Apply.
    pub authoring_revision: &'a str,
    pub cancelled: Arc<AtomicBool>,
    pub auth_cancelled: Arc<AtomicBool>,
    pub auth_deadline: Instant,
    pub editor_lease: super::EditorLease,
}

impl Generation<'_> {
    pub(crate) fn context(&self) -> Json {
        let selected = |name| match self.snapshot.get(name) {
            Some(Json::String(value)) => Some(value.as_str()),
            _ => None,
        };
        let work = desen_agent::context::Work {
            scope: &self.scope,
            page: selected("page"),
            selection: selected("selection"),
            request: self.prompt,
            opened: true,
        };
        Json::Object(vec![
            ("prompt".into(), Json::String(self.prompt.into())),
            ("work".into(), Json::String(work.message())),
            ("authoring_revision".into(), Json::String(self.authoring_revision.into())),
            ("snapshot".into(), self.snapshot.clone()),
        ])
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
            || self.auth_cancelled.load(Ordering::Acquire)
            || Instant::now() >= self.auth_deadline
            || self.editor_lease.is_cancelled()
    }
}

#[derive(Debug, Clone)]
pub enum ProviderEvent {
    Progress(String),
    ToolCall {
        id: String,
        request: Json,
    },
    /// Emitted only for the provider's positively acknowledged completed event;
    /// EOF, a closed connection or partial tool output are never completion.
    Completed,
}

/// One provider conversation per worker, with no assumed SDK/OAuth behavior.
/// An implementation must authorize a real connection and its actual catalog,
/// preserve the selected subscription billing route, and observe cancellation.
pub trait Transport {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure>;
    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure>;
    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure>;
    fn tool_result(&mut self, id: &str, response: &Json) -> Result<(), Failure>;
    fn cancel(&mut self) -> Result<(), Failure>;
    /// Only actual metadata observed in this conversation; no account-wide estimates.
    fn usage(&self) -> super::usage::Snapshot {
        super::usage::Snapshot::default()
    }
}

/// Explicit production default. It cannot claim a connected account, model,
/// quota or generated result before the provider flow is supported/configured.
pub struct Unconfigured {
    pub provider: Provider,
}

impl Transport for Unconfigured {
    fn authorize(&mut self, _: &str, _: &str, _: &str) -> Result<Provider, Failure> {
        Err(Failure::new(match self.provider {
            Provider::ChatGpt => FailureKind::Unconfigured,
            Provider::Claude => FailureKind::ApprovalRequired,
        }))
    }
    fn begin(&mut self, _: Generation<'_>) -> Result<(), Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }
    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }
    fn tool_result(&mut self, _: &str, _: &Json) -> Result<(), Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }
}
