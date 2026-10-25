//! Personal, local Sign in with ChatGPT. No API key or other application's
//! credentials are read. The host must explicitly select its owning account.

mod identity;
mod network;
mod quota;
mod responses;
mod store;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use desen_core::base::json::Json;
use openidconnect::{CsrfToken, Nonce, PkceCodeChallenge};

use super::accounts::{AuthContext, Disconnection, Login, LoginPhase};
use super::http::{Availability, Connection, Factory, Model, ProviderStatus};
use super::{Failure, FailureKind, Provider, Transport};
use network::{Network, Request};
use store::{Registration, Store};

#[derive(Clone, Copy)]
pub struct Limits {
    pub attempts: usize,
    pub connections: usize,
    pub login_lifetime: Duration,
    pub connect_timeout: Duration,
    pub request_timeout: Duration,
    pub body_bytes: usize,
    pub stream_bytes: usize,
    /// All output items reserved across HTTP rounds, including unfinished items.
    pub output_items: usize,
}

pub struct Config {
    pub root: PathBuf,
    pub owner: String,
    pub redirect_uri: String,
    pub limits: Limits,
}

#[derive(Clone)]
pub struct ChatGpt(Arc<Inner>);

struct Inner {
    config: Config,
    network: Arc<dyn Network>,
    store: Store,
    attempts: Mutex<BTreeMap<String, Attempt>>,
}

struct Attempt {
    context: AuthContext,
    deadline: Instant,
    state: CsrfToken,
    nonce: String,
    verifier: Option<String>,
    saved: Option<Registration>,
    issued: Option<String>,
    cancelled: Arc<AtomicBool>,
    busy: bool,
    observed: bool,
    login: Login,
}

impl Attempt {
    fn active(&self) -> bool {
        self.context.is_active() && Instant::now() < self.deadline && !self.cancelled.load(Ordering::Acquire)
    }
    fn owned(&self, context: &AuthContext) -> bool {
        self.context.account == context.account && self.context.session == context.session
    }
    fn update(&mut self) {
        if self.login.phase == LoginPhase::Pending && !self.active() {
            self.cancelled.store(true, Ordering::Release);
            self.login.phase = LoginPhase::Cancelled;
            self.login.authorization_url = None;
            self.verifier = None;
        }
    }
}

impl ChatGpt {
    pub fn new(config: Config) -> Result<Self, Failure> {
        validate(&config)?;
        let network = network::Http::new(config.limits)?;
        Self::with_network(config, network)
    }

    fn with_network(config: Config, network: Arc<dyn Network>) -> Result<Self, Failure> {
        validate(&config)?;
        let store = Store::open(&config.root, &config.owner, config.limits.body_bytes)?;
        Ok(Self(Arc::new(Inner { config, network, store, attempts: Mutex::new(BTreeMap::new()) })))
    }

    fn owner(&self, account: &str) -> Result<(), Failure> {
        if account == self.0.config.owner { Ok(()) } else { Err(fail(FailureKind::Missing)) }
    }

    fn authenticate(&self, context: &AuthContext) -> Result<(), Failure> {
        context.require_active()?;
        self.owner(&context.account)
    }

    fn access(&self, id: &str) -> Result<Registration, Failure> {
        let deadline = Instant::now()
            .checked_add(self.0.config.limits.request_timeout)
            .ok_or_else(|| fail(FailureKind::InvalidRequest))?;
        let previous = loop {
            let mut state = self.0.store.state.lock().map_err(|_| fail(FailureKind::Unavailable))?;
            let record = state
                .registration
                .as_ref()
                .filter(|record| record.id == id)
                .ok_or_else(|| fail(FailureKind::Missing))?;
            if record.cancelled.load(Ordering::Acquire) {
                return Err(fail(FailureKind::Reauthentication));
            }
            let tokens = record.tokens.as_ref().ok_or_else(|| fail(FailureKind::Reauthentication))?;
            if !tokens.direct() {
                return Err(fail(FailureKind::Permission));
            }
            if tokens.expires > unix_time()? {
                return Ok(record.clone());
            }
            if tokens.refresh.is_empty() {
                return Err(fail(FailureKind::Reauthentication));
            }
            if !state.refreshing {
                let previous = record.clone();
                state.refreshing = true;
                break previous;
            }
            let timeout =
                deadline.checked_duration_since(Instant::now()).ok_or_else(|| fail(FailureKind::Network))?;
            let (_state, result) = self
                .0
                .store
                .changed
                .wait_timeout(state, timeout)
                .map_err(|_| fail(FailureKind::Unavailable))?;
            if result.timed_out() {
                return Err(fail(FailureKind::Network));
            }
        };
        let _refresh = Refresh(&self.0.store);
        let tokens = previous.tokens.as_ref().ok_or_else(|| fail(FailureKind::Reauthentication))?;
        let mut request = Request::get(network::TOKEN);
        request.form = Some(form(&[
            ("grant_type", "refresh_token"),
            ("client_id", &previous.client),
            ("refresh_token", &tokens.refresh),
            ("resource", network::RESOURCE),
        ]));
        let value = network::json(self.0.network.as_ref(), request, self.0.config.limits.body_bytes)?;
        let (tokens, _) = identity::read_tokens(
            self.0.network.as_ref(),
            self.0.config.limits,
            &value,
            identity::TokenContext {
                client: &previous.client,
                nonce: &previous.nonce,
                previous: Some(&previous),
                refreshing: true,
            },
        )?;
        {
            let mut state = self.0.store.state.lock().map_err(|_| fail(FailureKind::Unavailable))?;
            let current = state
                .registration
                .as_mut()
                .filter(|record| {
                    record.id == id
                        && record.version == previous.version
                        && !record.cancelled.load(Ordering::Acquire)
                })
                .ok_or_else(|| fail(FailureKind::InvalidState))?;
            current.version = current.version.checked_add(1).ok_or_else(|| fail(FailureKind::Unavailable))?;
            current.tokens = Some(tokens);
        }
        self.0.store.persist()?;
        let current = self.0.store.registration()?.ok_or_else(|| fail(FailureKind::Missing))?;
        if current.cancelled.load(Ordering::Acquire) {
            return Err(fail(FailureKind::Reauthentication));
        }
        Ok(current)
    }

    fn catalog(&self, id: &str) -> Result<(Registration, Vec<Model>), Failure> {
        let record = self.access(id)?;
        let mut request = Request::get(network::MODELS);
        request.bearer =
            Some(record.tokens.as_ref().ok_or_else(|| fail(FailureKind::Reauthentication))?.access.clone());
        let value = network::json(self.0.network.as_ref(), request, self.0.config.limits.body_bytes)?;
        if record.cancelled.load(Ordering::Acquire) {
            return Err(fail(FailureKind::Reauthentication));
        }
        let Some(Json::Array(models)) = value.get("models") else {
            return Err(fail(FailureKind::Network));
        };
        let mut ids = std::collections::BTreeSet::new();
        let mut result = Vec::new();
        for model in models {
            if model.get("visibility") != Some(&text("list")) {
                continue;
            }
            let id = text_at(model, "slug")?;
            let label = text_at(model, "display_name")?;
            if !ids.insert(id.to_owned())
                || id.chars().any(char::is_control)
                || label.chars().any(char::is_control)
            {
                return Err(fail(FailureKind::Network));
            }
            result.push(Model { id: id.into(), label: label.into() });
        }
        Ok((record, result))
    }

    fn complete(&self, id: &str, query: &BTreeMap<String, String>) -> Result<(), Failure> {
        let (context, cancelled, nonce, verifier, saved, issued, deadline) = {
            let mut attempts = self.0.attempts.lock().map_err(|_| fail(FailureKind::Unavailable))?;
            let attempt = attempts.get_mut(id).ok_or_else(|| fail(FailureKind::Missing))?;
            attempt.update();
            if attempt.busy || attempt.login.phase != LoginPhase::Pending || !attempt.active() {
                return Err(fail(FailureKind::InvalidState));
            }
            if query.contains_key("error") {
                attempt.login.phase = LoginPhase::Failed;
                attempt.login.failure = Some(fail(FailureKind::Permission));
                attempt.login.authorization_url = None;
                attempt.verifier = None;
                return Err(fail(FailureKind::Permission));
            }
            let verifier = attempt.verifier.take().ok_or_else(|| fail(FailureKind::InvalidState))?;
            attempt.busy = true;
            attempt.login.authorization_url = None;
            (
                attempt.context.clone(),
                attempt.cancelled.clone(),
                attempt.nonce.clone(),
                verifier,
                attempt.saved.clone(),
                attempt.issued.clone(),
                attempt.deadline,
            )
        };
        let mut running = LoginRun { owner: self, id, finished: false };
        let result = (|| {
            let client = match (issued.as_deref(), query.get("client_id")) {
                (Some(previous), None) => previous.to_owned(),
                (Some(previous), Some(client)) if client == previous => client.clone(),
                (None, Some(client))
                    if !client.is_empty() && client != "dynamic_agent_client" && client.len() <= 256 =>
                {
                    client.clone()
                }
                _ => return Err(fail(FailureKind::Permission)),
            };
            self.0.store.issue(&client, issued.as_deref())?;
            let code = query
                .get("code")
                .filter(|code| !code.is_empty())
                .ok_or_else(|| fail(FailureKind::InvalidRequest))?;
            identity::discovery(self.0.network.as_ref(), self.0.config.limits.body_bytes)?;
            let mut request = Request::get(network::TOKEN);
            request.form = Some(form(&[
                ("grant_type", "authorization_code"),
                ("client_id", &client),
                ("code", code),
                ("code_verifier", &verifier),
                ("redirect_uri", &self.0.config.redirect_uri),
                ("resource", network::RESOURCE),
            ]));
            let value = network::json(self.0.network.as_ref(), request, self.0.config.limits.body_bytes)?;
            let (tokens, identity) = identity::read_tokens(
                self.0.network.as_ref(),
                self.0.config.limits,
                &value,
                identity::TokenContext {
                    client: &client,
                    nonce: &nonce,
                    previous: saved.as_ref(),
                    refreshing: false,
                },
            )?;
            context.require_active()?;
            if cancelled.load(Ordering::Acquire) || Instant::now() >= deadline {
                return Err(fail(FailureKind::InvalidState));
            }
            let record = Registration {
                id: saved.as_ref().map_or_else(random_id, |record| Ok(record.id.clone()))?,
                client,
                subject: identity.subject,
                label: identity.label,
                nonce,
                tokens: Some(tokens),
                version: saved
                    .as_ref()
                    .map_or(Some(1), |record| record.version.checked_add(1))
                    .ok_or_else(|| fail(FailureKind::Unavailable))?,
                cancelled: Arc::new(AtomicBool::new(false)),
            };
            let connection = record.id.clone();
            let version = record.version;
            self.0.store.install(record, saved.as_ref().map(|record| record.version))?;
            if !context.is_active() || cancelled.load(Ordering::Acquire) || Instant::now() >= deadline {
                let _ = self.0.store.disable_version(&connection, Some(version));
                return Err(fail(FailureKind::InvalidState));
            }
            Ok((connection, version))
        })();
        let mut attempts = self.0.attempts.lock().map_err(|_| fail(FailureKind::Unavailable))?;
        let attempt = attempts.get_mut(id).ok_or_else(|| fail(FailureKind::Missing))?;
        attempt.busy = false;
        attempt.update();
        if attempt.login.phase == LoginPhase::Pending {
            match &result {
                Ok((connection, _)) => {
                    attempt.login.phase = LoginPhase::Connected;
                    attempt.login.connection = Some(connection.clone());
                }
                Err(error) => {
                    attempt.login.phase = LoginPhase::Failed;
                    attempt.login.failure = Some(error.clone());
                }
            }
        }
        let accepted = attempt.login.phase == LoginPhase::Connected;
        running.finished = true;
        drop(attempts);
        match result {
            Ok((connection, version)) if !accepted => {
                let _ = self.0.store.disable_version(&connection, Some(version));
                Err(fail(FailureKind::InvalidState))
            }
            result => result.map(|_| ()),
        }
    }
}

impl Factory for ChatGpt {
    fn providers(&self, account: &str) -> Result<Vec<ProviderStatus>, Failure> {
        self.owner(account)?;
        Ok(vec![ProviderStatus { provider: Provider::ChatGpt, availability: Availability::Ready }])
    }
    fn connections(&self, account: &str) -> Result<Vec<Connection>, Failure> {
        self.owner(account)?;
        let Some(record) = self.0.store.registration()? else {
            return Ok(Vec::new());
        };
        let Some(tokens) = &record.tokens else {
            return Ok(Vec::new());
        };
        let (record, models) = if tokens.direct() { self.catalog(&record.id)? } else { (record, Vec::new()) };
        Ok(vec![Connection {
            id: record.id,
            label: record.label,
            provider: Provider::ChatGpt,
            models,
            revoked: Some(record.cancelled),
        }])
    }
    fn quotas(&self, context: &AuthContext) -> Result<Vec<super::quota::Account>, Failure> {
        quota::read(self, context)
    }
    fn transport(&self, account: &str, connection: &str) -> Result<Box<dyn Transport + Send>, Failure> {
        self.owner(account)?;
        let record = self
            .0
            .store
            .registration()?
            .filter(|record| record.id == connection)
            .ok_or_else(|| fail(FailureKind::Missing))?;
        if record.cancelled.load(Ordering::Acquire) {
            return Err(fail(FailureKind::Reauthentication));
        }
        Ok(Box::new(responses::Stream::new(self.clone(), connection.into(), record.cancelled)))
    }
    fn begin_login(&self, context: AuthContext, provider: Provider) -> Result<Login, Failure> {
        self.authenticate(&context)?;
        if provider != Provider::ChatGpt {
            return Err(fail(FailureKind::Missing));
        }
        let mut attempts = self.0.attempts.lock().map_err(|_| fail(FailureKind::Unavailable))?;
        self.authenticate(&context)?;
        attempts.retain(|_, attempt| {
            attempt.update();
            attempt.busy
                || (attempt.context.is_active()
                    && Instant::now() < attempt.deadline
                    && (attempt.login.phase == LoginPhase::Pending || !attempt.observed))
        });
        if attempts.len() >= self.0.config.limits.attempts {
            return Err(fail(FailureKind::ResourceLimit));
        }
        let saved = self.0.store.registration()?;
        let issued = self.0.store.issued()?;
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let state = CsrfToken::new_random();
        let nonce = Nonce::new_random();
        let mut url =
            openidconnect::url::Url::parse(network::AUTHORIZE).map_err(|_| fail(FailureKind::Unavailable))?;
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("client_id", issued.as_deref().unwrap_or("dynamic_agent_client"))
                .append_pair("ext_agent_host_id", &self.0.store.host)
                .append_pair("response_type", "code")
                .append_pair("redirect_uri", &self.0.config.redirect_uri)
                .append_pair(
                    "scope",
                    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct",
                )
                .append_pair("resource", network::RESOURCE)
                .append_pair("state", state.secret())
                .append_pair("nonce", nonce.secret())
                .append_pair("code_challenge_method", "S256")
                .append_pair("code_challenge", challenge.as_str());
            if issued.is_none() {
                query.append_pair("agent_name_hint", "Desen App");
            }
            if saved.as_ref().and_then(|saved| saved.tokens.as_ref()).is_some_and(|tokens| !tokens.direct()) {
                // This is an explicit settings action after declined plan use,
                // rather than forced consent on every returning sign-in.
                query.append_pair("prompt", "consent");
            }
        }
        let id = random_id()?;
        let login = Login {
            id: id.clone(),
            provider,
            phase: LoginPhase::Pending,
            authorization_url: Some(url.into()),
            user_code: None,
            connection: None,
            failure: None,
        };
        let deadline = Instant::now()
            .checked_add(self.0.config.limits.login_lifetime)
            .ok_or_else(|| fail(FailureKind::InvalidRequest))?
            .min(context.deadline);
        attempts.insert(
            id,
            Attempt {
                context,
                deadline,
                state,
                nonce: nonce.secret().clone(),
                verifier: Some(verifier.secret().clone()),
                saved,
                issued,
                cancelled: Arc::new(AtomicBool::new(false)),
                busy: false,
                observed: false,
                login: login.clone(),
            },
        );
        Ok(login)
    }
    fn login_status(&self, context: &AuthContext, id: &str) -> Result<Login, Failure> {
        self.authenticate(context)?;
        let mut attempts = self.0.attempts.lock().map_err(|_| fail(FailureKind::Unavailable))?;
        let attempt = attempts
            .get_mut(id)
            .filter(|attempt| attempt.owned(context))
            .ok_or_else(|| fail(FailureKind::Missing))?;
        attempt.update();
        if attempt.login.phase != LoginPhase::Pending {
            attempt.observed = true;
        }
        Ok(attempt.login.clone())
    }
    fn cancel_login(&self, context: &AuthContext, id: &str) -> Result<(), Failure> {
        self.authenticate(context)?;
        let mut attempts = self.0.attempts.lock().map_err(|_| fail(FailureKind::Unavailable))?;
        let attempt = attempts
            .get_mut(id)
            .filter(|attempt| attempt.owned(context))
            .ok_or_else(|| fail(FailureKind::Missing))?;
        if attempt.login.phase == LoginPhase::Connected {
            return Err(fail(FailureKind::InvalidState));
        }
        attempt.cancelled.store(true, Ordering::Release);
        attempt.update();
        attempt.observed = true;
        Ok(())
    }
    fn disconnect(&self, account: &str, connection: &str) -> Result<Disconnection, Failure> {
        self.owner(account)?;
        let record = self.0.store.disable(connection)?;
        let Some(tokens) = record.tokens.filter(|tokens| !tokens.refresh.is_empty()) else {
            return Ok(Disconnection { remote_confirmed: false });
        };
        let result = (|| {
            let url = identity::discovery(self.0.network.as_ref(), self.0.config.limits.body_bytes)?;
            let mut request = Request::get(&url);
            request.form = Some(form(&[
                ("token", &tokens.refresh),
                ("token_type_hint", "refresh_token"),
                ("client_id", &record.client),
            ]));
            let mut response = self.0.network.send(request)?;
            network::bytes(&mut response, self.0.config.limits.body_bytes)?;
            Ok::<bool, Failure>(response.status == 200)
        })();
        Ok(Disconnection { remote_confirmed: result.unwrap_or(false) })
    }
    fn callback_path(&self) -> Option<String> {
        Some("/app/v1/ai/auth/chatgpt/callback".into())
    }
    fn complete_login(&self, raw: &str) -> Result<(), Failure> {
        let query = identity::query(raw, self.0.config.limits.body_bytes)?;
        let state = query.get("state").ok_or_else(|| fail(FailureKind::InvalidRequest))?;
        let returned = CsrfToken::new(state.clone());
        let id = self
            .0
            .attempts
            .lock()
            .map_err(|_| fail(FailureKind::Unavailable))?
            .iter()
            .find(|(_, attempt)| attempt.state == returned)
            .map(|(id, _)| id.clone())
            .ok_or_else(|| fail(FailureKind::Missing))?;
        self.complete(&id, &query)
    }
}

struct Refresh<'a>(&'a Store);
impl Drop for Refresh<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.state.lock() {
            state.refreshing = false;
        }
        self.0.changed.notify_all();
    }
}
struct LoginRun<'a> {
    owner: &'a ChatGpt,
    id: &'a str,
    finished: bool,
}
impl Drop for LoginRun<'_> {
    fn drop(&mut self) {
        if !self.finished
            && let Ok(mut attempts) = self.owner.0.attempts.lock()
            && let Some(attempt) = attempts.get_mut(self.id)
        {
            attempt.busy = false;
            attempt.login.phase = LoginPhase::Failed;
            attempt.login.failure = Some(fail(FailureKind::Unavailable));
        }
    }
}

fn validate(config: &Config) -> Result<(), Failure> {
    let limits = config.limits;
    if !cfg!(unix) {
        return Err(fail(FailureKind::Unavailable));
    }
    if !crate::storage::identifier(&config.owner)
        || config.redirect_uri != "http://127.0.0.1:8000/app/v1/ai/auth/chatgpt/callback"
        || limits.attempts == 0
        || limits.connections == 0
        || limits.output_items == 0
        || limits.body_bytes == 0
        || limits.stream_bytes == 0
        || limits.body_bytes > desen_core::authoring::MAX_REQUEST_BYTES
        || limits.stream_bytes > desen_core::authoring::MAX_REQUEST_BYTES
        || [limits.login_lifetime, limits.connect_timeout, limits.request_timeout]
            .iter()
            .any(|duration| duration.is_zero() || Instant::now().checked_add(*duration).is_none())
    {
        return Err(fail(FailureKind::InvalidRequest));
    }
    Ok(())
}
fn fail(kind: FailureKind) -> Failure {
    Failure::new(kind)
}
fn random_id() -> Result<String, Failure> {
    crate::storage::random_identifier()
        .map(|id| format!("chatgpt-{id}"))
        .map_err(|_| fail(FailureKind::Unavailable))
}
fn valid_id(id: &str) -> bool {
    id.strip_prefix("chatgpt-").is_some_and(crate::storage::identifier)
}
fn text(value: &str) -> Json {
    Json::String(value.into())
}
fn number(value: u64) -> Json {
    Json::Number(value as f64)
}
fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(key, value)| (key.into(), value)).collect())
}
fn text_at<'a>(value: &'a Json, key: &str) -> Result<&'a str, Failure> {
    match value.get(key) {
        Some(Json::String(value)) if !value.is_empty() => Ok(value),
        _ => Err(fail(FailureKind::Network)),
    }
}
fn integer(value: &Json, key: &str) -> Result<u64, Failure> {
    match value.get(key) {
        Some(Json::Number(value))
            if value.is_finite() && (0. ..=9_007_199_254_740_991.).contains(value) && value.fract() == 0. =>
        {
            Ok(*value as u64)
        }
        _ => Err(fail(FailureKind::Network)),
    }
}
fn parse(bytes: &[u8]) -> Result<Json, Failure> {
    crate::storage::parse(bytes).map_err(|_| fail(FailureKind::Network))
}
fn unix_time() -> Result<u64, Failure> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_secs())
        .map_err(|_| fail(FailureKind::Unavailable))
}
fn form(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    fields.iter().map(|(key, value)| ((*key).into(), (*value).into())).collect()
}
