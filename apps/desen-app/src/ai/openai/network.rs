use std::io::Read;
use std::sync::Arc;

use openidconnect::reqwest::{blocking::Client, header::HeaderMap, redirect::Policy};

use super::{Failure, FailureKind, Json, Limits, fail, parse, text_at};

pub(super) const ISSUER: &str = "https://auth.openai.com";
pub(super) const DISCOVERY: &str = "https://auth.openai.com/.well-known/openid-configuration";
pub(super) const AUTHORIZE: &str = "https://auth.openai.com/api/accounts/authorize";
pub(super) const TOKEN: &str = "https://auth.openai.com/api/accounts/oauth/token";
pub(super) const JWKS: &str = "https://auth.openai.com/.well-known/jwks.json";
pub(super) const RESOURCE: &str = "https://api.openai.com/v1";
pub(super) const MODELS: &str = "https://api.openai.com/v1/models";
pub(super) const RESPONSES: &str = "https://api.openai.com/v1/responses";

pub(super) struct Request {
    pub url: String,
    pub bearer: Option<String>,
    pub form: Option<Vec<(String, String)>>,
    pub json: Option<Json>,
}

impl Request {
    pub fn get(url: &str) -> Self {
        Self { url: url.into(), bearer: None, form: None, json: None }
    }
}

pub(super) struct Response {
    pub status: u16,
    pub request_id: Option<String>,
    pub content_type: String,
    pub content_type_state: ContentTypeState,
    pub body: Box<dyn Read + Send>,
}

pub(super) enum ContentTypeState {
    Absent,
    Empty,
    InvalidText,
    Present,
}

impl ContentTypeState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Empty => "empty",
            Self::InvalidText => "invalid-text",
            Self::Present => "present",
        }
    }
}

fn content_type(headers: &HeaderMap) -> (ContentTypeState, String) {
    let Some(value) = headers.get("content-type") else {
        return (ContentTypeState::Absent, String::new());
    };
    let Ok(value) = value.to_str() else {
        return (ContentTypeState::InvalidText, String::new());
    };
    let state = if value.trim().is_empty() { ContentTypeState::Empty } else { ContentTypeState::Present };
    (state, value.split(';').next().unwrap_or("").trim().to_owned())
}

pub(super) trait Network: Send + Sync {
    fn send(&self, request: Request) -> Result<Response, Failure>;
}

pub(super) struct Http(Client, usize);

impl Http {
    pub fn new(limits: Limits) -> Result<Arc<Self>, Failure> {
        let client = Client::builder()
            .redirect(Policy::none())
            .connect_timeout(limits.connect_timeout)
            .timeout(limits.request_timeout)
            .https_only(true)
            .build()
            .map_err(|_| fail(FailureKind::Unavailable))?;
        Ok(Arc::new(Self(client, limits.body_bytes)))
    }
}

impl Network for Http {
    fn send(&self, request: Request) -> Result<Response, Failure> {
        let url =
            openidconnect::url::Url::parse(&request.url).map_err(|_| fail(FailureKind::InvalidRequest))?;
        let fixed = [DISCOVERY, TOKEN, JWKS, MODELS, RESPONSES].contains(&request.url.as_str());
        // Discovery may choose a revocation path, but cannot redirect secrets
        // to another origin, a query, a user-info URL or a fragment.
        if !fixed
            && !(url.scheme() == "https"
                && url.host_str() == Some("auth.openai.com")
                && url.port().is_none()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none())
        {
            return Err(fail(FailureKind::Permission));
        }
        let mut builder =
            if request.form.is_some() || request.json.is_some() { self.0.post(url) } else { self.0.get(url) };
        if let Some(bearer) = request.bearer {
            builder = builder.bearer_auth(bearer);
        }
        if let Some(form) = request.form {
            let encoded = openidconnect::url::form_urlencoded::Serializer::new(String::new())
                .extend_pairs(&form)
                .finish();
            if encoded.len() > self.1 {
                return Err(fail(FailureKind::ResourceLimit));
            }
            builder = builder.header("content-type", "application/x-www-form-urlencoded").body(encoded);
        }
        if let Some(json) = request.json {
            let encoded = json.to_text();
            if encoded.len() > self.1 {
                return Err(fail(FailureKind::ResourceLimit));
            }
            builder = builder.header("content-type", "application/json").body(encoded);
        }
        let response = builder.send().map_err(|_| fail(FailureKind::Network))?;
        let request_id = response
            .headers()
            .get("x-request-id")
            .or_else(|| response.headers().get("openai-request-id"))
            .and_then(|value| value.to_str().ok())
            .filter(|value| {
                value.starts_with("req_")
                    && value.len() <= 128
                    && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            })
            .map(str::to_owned);
        let (content_type_state, content_type) = content_type(response.headers());
        Ok(Response {
            status: response.status().as_u16(),
            request_id,
            content_type,
            content_type_state,
            body: Box::new(response),
        })
    }
}

pub(super) fn bytes(response: &mut Response, limit: usize) -> Result<Vec<u8>, Failure> {
    let mut bytes = Vec::new();
    response
        .body
        .by_ref()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| fail(FailureKind::Network))?;
    if bytes.len() > limit { Err(fail(FailureKind::ResourceLimit)) } else { Ok(bytes) }
}

pub(super) fn json(network: &dyn Network, request: Request, limit: usize) -> Result<Json, Failure> {
    let mut response = network.send(request)?;
    let body = bytes(&mut response, limit)?;
    if response.status != 200 {
        return Err(provider_error(response.status, response.request_id, parse(&body).ok().as_ref()));
    }
    parse(&body)
}

pub(super) fn provider_error(status: u16, request_id: Option<String>, body: Option<&Json>) -> Failure {
    let code = body
        .and_then(|body| {
            // Responses SSE error events use top-level code/message fields;
            // ordinary HTTP errors and response.failed use error.code.
            if body.get("type") == Some(&super::text("error")) { Some(body) } else { body.get("error") }
        })
        .and_then(|error| text_at(error, "code").ok());
    let known = code.and_then(known_error);
    let mut error = fail(known.unwrap_or(match status {
        400 | 422 => FailureKind::InvalidRequest,
        429 => FailureKind::Quota,
        401 => FailureKind::Reauthentication,
        403 => FailureKind::Permission,
        500..=599 => FailureKind::Unavailable,
        _ => FailureKind::ProviderFailure,
    }));
    error.http_status = Some(status);
    error.request_id = request_id;
    // Only documented fixed codes are retained, never messages/details or an
    // arbitrary token-shaped code supplied in a provider response.
    error.provider_code = code.filter(|_| known.is_some()).map(str::to_owned);
    error
}

fn known_error(code: &str) -> Option<FailureKind> {
    Some(match code {
        "server_error" => FailureKind::ProviderFailure,
        "insufficient_quota" | "rate_limit_exceeded" | "subscription_sharing_usage_limit_exceeded" => {
            FailureKind::Quota
        }
        "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => {
            FailureKind::Unavailable
        }
        "access_denied"
        | "subscription_sharing_user_not_eligible"
        | "subscription_sharing_route_not_supported"
        | "chatpass_v2_scope_not_authorized"
        | "chatpass_v2_invalid_authorization_context" => FailureKind::Permission,
        "subscription_sharing_unsupported_capability" | "invalid_scope" | "invalid_client" => {
            FailureKind::InvalidRequest
        }
        "invalid_grant"
        | "invalid_refresh_token"
        | "token_expired"
        | "refresh_token_expired"
        | "refresh_token_invalidated"
        | "refresh_token_reused"
        | "subscription_sharing_invalid_user" => FailureKind::Reauthentication,
        "model_not_found" => FailureKind::ModelUnavailable,
        _ => return None,
    })
}
