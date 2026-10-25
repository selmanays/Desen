//! Account-private designer projects and revocable cookie sessions. This
//! service owns authentication; the general engine and store do not.

#![forbid(unsafe_code)]

mod adoption;
pub mod ai;
mod auth;
mod download;
pub mod http;
mod publication;
mod storage;
mod targets;

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use desen_core::base::{base64, json::Json};
use desen_store::{Files, Revision, Store};

use auth::{Account, Auth, SessionPolicy};
use http::{Reply, Request};
use targets::Targets;

pub const API_PREFIX: &str = "/app/v1";
pub const MAX_PROJECT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_PROJECT_FILES: usize = 4096;
pub const MAX_BODY_BYTES: usize = 24 * 1024 * 1024;
pub const MAX_AUTH_BODY_BYTES: usize = 4096;
const MAX_PROJECT_LIST_ENTRIES: usize = 1024;

#[derive(Debug)]
pub enum Error {
    Invalid(String),
    Missing,
    Conflict,
    Limit,
    Io(std::io::Error),
    Store(desen_store::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => f.write_str(message),
            Self::Missing => f.write_str("project was not found"),
            Self::Conflict => f.write_str("account already exists"),
            Self::Limit => f.write_str("project list exceeds the response entry limit"),
            Self::Io(error) => error.fmt(f),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}
impl From<desen_store::Error> for Error {
    fn from(error: desen_store::Error) -> Self {
        Self::Store(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieSecurity {
    Secure,
    /// Explicit development configuration, accepted only for loopback HTTP.
    LoopbackDevelopment,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub origin: String,
    pub cookie_security: CookieSecurity,
    pub session_lifetime_ms: u64,
}

impl Config {
    pub fn new(origin: &str) -> Self {
        Self {
            origin: origin.into(),
            cookie_security: CookieSecurity::Secure,
            session_lifetime_ms: 24 * 60 * 60 * 1000,
        }
    }

    fn validate(&self) -> Result<&str, Error> {
        let (scheme, authority) = self
            .origin
            .split_once("://")
            .ok_or_else(|| Error::Invalid("origin needs a scheme and host".into()))?;
        if authority.is_empty()
            || authority.len() > 300
            || authority.contains(['/', '?', '#', '@'])
            || !authority
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b':' | b'[' | b']'))
        {
            return Err(Error::Invalid("origin must have one plain host and optional port".into()));
        }
        let host = if authority.starts_with('[') {
            let end = authority.find(']').ok_or_else(|| Error::Invalid("invalid origin host".into()))?;
            let suffix = &authority[end + 1..];
            validate_port(suffix)?;
            if authority[1..end].parse::<std::net::Ipv6Addr>().is_err() {
                return Err(Error::Invalid("invalid IPv6 origin host".into()));
            }
            &authority[..=end]
        } else {
            let (host, suffix) =
                authority.split_once(':').map_or((authority, ""), |(host, port)| (host, port));
            if host.is_empty()
                || host.starts_with('.')
                || host.ends_with('.')
                || host
                    .split('.')
                    .any(|label| label.is_empty() || label.starts_with('-') || label.ends_with('-'))
            {
                return Err(Error::Invalid("invalid origin host".into()));
            }
            if authority.contains(':') {
                validate_port(&format!(":{suffix}"))?;
            }
            host
        };
        let loopback = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
        let allowed_origin = (scheme == "http" && loopback)
            || (scheme == "https" && self.cookie_security == CookieSecurity::Secure);
        if !allowed_origin
            || self.session_lifetime_ms < 60_000
            || self.session_lifetime_ms > 7 * 24 * 60 * 60 * 1000
        {
            return Err(Error::Invalid("public origins require HTTPS and secure cookies; session lifetime must be one minute to seven days".into()));
        }
        Ok(authority)
    }
}

fn validate_port(suffix: &str) -> Result<(), Error> {
    if !suffix.is_empty()
        && suffix.strip_prefix(':').is_none_or(|port| {
            port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) || port.parse::<u16>().is_err()
        })
    {
        return Err(Error::Invalid("invalid origin port".into()));
    }
    Ok(())
}

pub struct App {
    root: PathBuf,
    config: Config,
    authority: String,
    auth: Auth,
    project_access: Mutex<()>,
    publisher: Option<publication::Publisher>,
    downloads: download::Downloads,
    ai: Option<ai::http::Backend>,
}

impl App {
    pub fn open(root: impl AsRef<Path>, config: Config) -> Result<Self, Error> {
        let authority = config.validate()?.to_owned();
        let root = storage::root(root.as_ref())?;
        storage::directory(&root.join("accounts"))?;
        let auth = Auth::open(&root)?;
        Ok(Self {
            root,
            config,
            authority,
            auth,
            project_access: Mutex::new(()),
            publisher: None,
            downloads: download::Downloads::default(),
            ai: None,
        })
    }

    /// Adds explicitly configured, account-authorized AI provider adapters.
    pub fn with_ai_backend(mut self, backend: ai::http::Backend) -> Self {
        self.ai = Some(backend.with_usage_root(self.root.join("ai").join("usage")));
        self
    }

    /// Resolve an existing owner for an explicitly local, personal provider
    /// configuration. HTTP clients cannot select or provision this identity.
    pub fn local_ai_configuration(&self, email: &str) -> Result<(String, PathBuf), Error> {
        if self.config.origin != "http://127.0.0.1:8000" {
            return Err(Error::Invalid("personal AI connections require http://127.0.0.1:8000".into()));
        }
        let owner = auth::existing_account(&self.root, email)?.id;
        let root = self.root.join("ai");
        storage::directory(&root)?;
        Ok((owner, root))
    }

    pub fn with_registry(
        mut self,
        registry: desen_registry::Registry,
        registry_url: &str,
    ) -> Result<Self, Error> {
        let url = registry_base_url(registry_url)?;
        self.publisher = Some(publication::Publisher::new(&self.root, registry, &url)?);
        Ok(self)
    }

    /// Provisioning is deliberately an operator action, outside the public API.
    pub fn create_account(
        root: impl AsRef<Path>,
        email: &str,
        name: &str,
        password: &str,
    ) -> Result<Json, Error> {
        let root = storage::root(root.as_ref())?;
        auth::create_account(&root, email, name, password).map(|account| account.user())
    }

    /// Offline operator adoption preserves an existing project's history and
    /// working files. Stop serving this root first; repeat the same project id,
    /// source and metadata to finish an interrupted adoption without duplicates.
    /// Metadata accepts a name and optional publish targets, never ownership.
    pub fn adopt_project(
        root: impl AsRef<Path>,
        email: &str,
        source: impl AsRef<Path>,
        project_id: &str,
        metadata: &Json,
    ) -> Result<Json, Error> {
        adoption::adopt(root.as_ref(), email, source.as_ref(), project_id, metadata)
    }

    /// Assign an explicit durable role through an operator action. Roles do not
    /// change the ownership checks on private projects or publication identities.
    pub fn assign_role(root: impl AsRef<Path>, email: &str, role: &str) -> Result<Json, Error> {
        storage::existing_directory(root.as_ref())?;
        let root = root.as_ref().canonicalize()?;
        auth::assign_role(&root, email, role).map(|account| account.user())
    }

    /// Tie a bootstrap publication to an existing account as an explicit,
    /// offline operator action. The public API never adopts existing packages.
    pub fn assign_publication_owner(
        root: impl AsRef<Path>,
        registry_root: impl AsRef<Path>,
        email: &str,
        identity: &str,
    ) -> Result<Json, Error> {
        storage::existing_directory(root.as_ref())?;
        let root = root.as_ref().canonicalize()?;
        let account = auth::existing_account(&root, email)?;
        let metadata = std::fs::symlink_metadata(registry_root.as_ref())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(Error::Invalid("registry root must be an existing ordinary directory".into()));
        }
        let registry = desen_registry::Registry::open(registry_root)
            .map_err(|error| Error::Invalid(error.to_string()))?;
        publication::Publisher::new(&root, registry, "")?.assign_owner(&account.id, identity)
    }

    pub fn handle(&self, request: &Request) -> Reply {
        match timestamp() {
            Ok(time_ms) => self.handle_at(request, time_ms),
            Err(_) => Reply::error(503, "server clock is unavailable"),
        }
    }

    /// The clock is supplied at the boundary so expiry is testable.
    pub fn handle_at(&self, request: &Request, time_ms: u64) -> Reply {
        match self.api(request, time_ms) {
            Ok(reply) => reply,
            Err(reply) => reply,
        }
    }

    /// The HTTP host can reject an unauthorized upload before allocating its body.
    pub fn preflight(&self, request: &Request) -> Result<(), Reply> {
        if self.ai_callback(request).is_some() {
            return self.check_ai_callback(request);
        }
        self.check_request(request)?;
        if request.target.starts_with("/app/v1/downloads/") {
            method(request, "GET")?;
            return Ok(());
        }
        if !matches!(request.target.as_str(), "/app/v1/login" | "/app/v1/current-user") {
            let time_ms = timestamp().map_err(|_| Reply::error(503, "server clock is unavailable"))?;
            self.auth
                .account(request, time_ms, self.cookie_name())?
                .ok_or_else(|| Reply::error(401, "sign in is required"))?;
        }
        Ok(())
    }

    /// A publication broker obtains the saved source through the same account
    /// authorization as project reads. Registry credentials stay in that broker.
    pub fn source(&self, request: &Request, project_id: &str) -> Result<Files, Reply> {
        self.check_request(request)?;
        let time_ms = timestamp().map_err(|_| Reply::error(503, "server clock is unavailable"))?;
        let account = self
            .auth
            .account(request, time_ms, self.cookie_name())?
            .ok_or_else(|| Reply::error(401, "sign in is required"))?;
        let _guard = self.project_access.lock().map_err(|_| Reply::error(503, "project storage is busy"))?;
        let (_, location) = self.project(&account, project_id).map_err(http_error)?;
        Store::open(location).and_then(|store| store.read(None)).map_err(|error| http_error(error.into()))
    }

    fn api(&self, request: &Request, time_ms: u64) -> Result<Reply, Reply> {
        if let Some((backend, query)) = self.ai_callback(request) {
            self.check_ai_callback(request)?;
            let connected = backend.complete_login(query).is_ok();
            // This navigation intentionally needs no App cookie: SameSite
            // cookies need not accompany a provider redirect. The provider
            // adapter consumes the one-use state bound to the initiating,
            // still-active App session before accepting any credential.
            return Ok(Reply {
                status: if connected { 200 } else { 400 },
                headers: vec![("Content-Type".into(), "text/plain; charset=utf-8".into())],
                body: if connected {
                    b"Sign-in received. Return to Desen and choose Check connection.".to_vec()
                } else {
                    b"Sign-in could not be completed. Return to Desen and try again.".to_vec()
                },
            });
        }
        self.check_request(request)?;
        let path = request
            .target
            .strip_prefix(API_PREFIX)
            .ok_or_else(|| Reply::error(404, "unknown App endpoint"))?;
        if path == "/login" {
            method(request, "POST")?;
            let body = body(request, &["email", "password"], &[])?;
            let email = text(&body, "email")?;
            let password = text(&body, "password")?;
            let (user, token) = self.auth.login(
                email,
                password,
                request,
                time_ms,
                SessionPolicy {
                    lifetime_ms: self.config.session_lifetime_ms,
                    cookie_name: self.cookie_name(),
                },
            )?;
            return Ok(Reply::json(200, user).with_header("Set-Cookie", self.cookie(&token, false)));
        }
        if path == "/current-user" {
            method(request, "GET")?;
            let user = self
                .auth
                .account(request, time_ms, self.cookie_name())?
                .map_or(Json::Null, |account| account.user());
            return Ok(Reply::json(200, user));
        }
        if let Some(token) = path.strip_prefix("/downloads/") {
            method(request, "GET")?;
            let (grant, account) = self.downloads.resolve(token, &self.auth, time_ms)?;
            let _guard =
                self.project_access.lock().map_err(|_| Reply::error(503, "project storage is busy"))?;
            let (name, location) = self.project(&account, &grant.project).map_err(http_error)?;
            let store = Store::open(location).map_err(|error| http_error(error.into()))?;
            if store.receipt().id != grant.revision {
                return Err(Reply::error(409, "project changed; prepare a new download link"));
            }
            return zip_reply(&store, &export_filename(&name, &grant.project));
        }
        let access = self
            .auth
            .access(request, time_ms, self.cookie_name())?
            .ok_or_else(|| Reply::error(401, "sign in is required"))?;
        let account = access.account;
        if path == "/logout" {
            method(request, "POST")?;
            self.auth.logout(request, self.cookie_name())?;
            if let Some(backend) = &self.ai {
                backend.cancel_session(&account.id, &access.identity);
            }
            return Ok(Reply::empty(204).with_header("Set-Cookie", self.cookie("", true)));
        }
        if path == "/ai" || path.starts_with("/ai/") {
            return self
                .ai
                .as_ref()
                .ok_or_else(|| Reply::error(503, "AI providers are not configured"))?
                .handle(&account.id, &access.identity, access.cancelled, access.deadline, request, path);
        }
        let _guard = self.project_access.lock().map_err(|_| Reply::error(503, "project storage is busy"))?;
        if path == "/projects" {
            return match request.method.as_str() {
                "GET" => self
                    .projects(&account)
                    .map(|items| Reply::json(200, Json::Array(items)))
                    .map_err(http_error),
                "POST" => {
                    self.create_project(&account, request, time_ms).map(|project| Reply::json(201, project))
                }
                _ => Err(Reply::error(405, "projects use GET or POST")),
            };
        }
        // A published version's archive, for the account that owns its
        // identity: what the developer builds the native outputs from.
        if let Some(publication) = path.strip_prefix("/publications/") {
            let [owner, name, version, "archive-file"] = publication.split('/').collect::<Vec<_>>()[..]
            else {
                return Err(Reply::error(404, "unknown App endpoint"));
            };
            method(request, "GET")?;
            let publisher =
                self.publisher.as_ref().ok_or_else(|| Reply::error(503, "publication is not configured"))?;
            return publisher
                .archive_file(&account.id, &format!("{owner}/{name}"), version)
                .map(|file| Reply::json(200, file));
        }
        let parts = path
            .strip_prefix("/projects/")
            .ok_or_else(|| Reply::error(404, "unknown App endpoint"))?
            .split('/')
            .collect::<Vec<_>>();
        let id = parts.first().copied().unwrap_or_default();
        let (name, location) = self.project(&account, id).map_err(http_error)?;
        let mut store = Store::open(location).map_err(|error| http_error(error.into()))?;
        match parts.as_slice() {
            [_] if request.method == "GET" => snapshot(id, &name, &store, None),
            [_] if request.method == "PUT" => {
                let body = body(request, &["revision", "files"], &["label", "checkpoint"])?;
                let expected = text(&body, "revision")?;
                let files = decode_files(body.get("files").unwrap_or(&Json::Null))?;
                ensure_snapshot_size(&files)?;
                let label = optional_text(&body, "label")?;
                let claim = match body.get("checkpoint") {
                    None | Some(Json::Null) => None,
                    Some(checkpoint) => Some(
                        self.ai
                            .as_ref()
                            .ok_or_else(|| Reply::error(503, "AI providers are not configured"))?
                            .checkpoint_save(
                                &account.id,
                                &access.identity,
                                checkpoint,
                                id,
                                expected,
                                &files,
                            )?,
                    ),
                };
                store.write(expected, &files, label, time_ms).map_err(|error| http_error(error.into()))?;
                if let Some(claim) = claim {
                    claim.committed(store.receipt());
                }
                snapshot(id, &name, &store, None)
            }
            [_, "history"] if request.method == "GET" => {
                let revisions = store
                    .history_limited(4096, http::MAX_RESPONSE_BYTES)
                    .map_err(|error| http_error(error.into()))?;
                Ok(Reply::json(200, Json::Array(revisions.iter().map(revision_json).collect())))
            }
            [_, "revisions", revision] if request.method == "GET" => {
                snapshot(id, &name, &store, Some(revision))
            }
            [_, "export"] if request.method == "GET" => {
                let files = store
                    .export_limited(http::MAX_RESPONSE_BYTES / 2, 16_384)
                    .map_err(|error| http_error(error.into()))?;
                Ok(Reply::json(200, encode_files(&files)))
            }
            [_, "export-link"] if request.method == "GET" => {
                let session = Auth::session_key(request, self.cookie_name())?;
                let token = self.downloads.issue(session, id, &store.receipt().id, time_ms)?;
                Ok(Reply::json(
                    200,
                    Json::Object(vec![
                        ("name".into(), Json::String(export_filename(&name, id))),
                        (
                            "url".into(),
                            Json::String(format!("{}{API_PREFIX}/downloads/{token}", self.config.origin)),
                        ),
                    ]),
                ))
            }
            [_, "export.zip" | "export-file"] if request.method == "GET" => {
                let bytes = store
                    .export_zip_limited(http::MAX_RESPONSE_BYTES, 16_384)
                    .map_err(|error| http_error(error.into()))?;
                let filename = export_filename(&name, id);
                if parts[1] == "export-file" {
                    // Include the decoded file bytes in the response allocation
                    // budget; JSON base64 must not hide that second allocation.
                    let encoded_size = bytes.len().div_ceil(3).saturating_mul(4);
                    let envelope_size = Json::Object(vec![
                        ("name".into(), Json::String(filename.clone())),
                        ("content".into(), file_json(&filename, "application/zip", &[])),
                    ])
                    .to_text()
                    .len();
                    if encoded_size.saturating_add(bytes.len()).saturating_add(envelope_size)
                        > http::MAX_RESPONSE_BYTES
                    {
                        return Err(Reply::error(413, "project ZIP exceeds the file response size limit"));
                    }
                    return Ok(Reply::json(
                        200,
                        Json::Object(vec![
                            ("name".into(), Json::String(filename.clone())),
                            ("content".into(), file_json(&filename, "application/zip", &bytes)),
                        ]),
                    ));
                }
                Ok(zip_bytes_reply(bytes, &filename))
            }
            [_, "targets"] if request.method == "GET" => {
                let (_, record) = self.record(&account, id).map_err(http_error)?;
                let targets = Targets::of_record(&record)
                    .map_err(|()| Reply::error(500, "invalid stored project metadata"))?;
                Ok(Reply::json(200, targets.to_json()))
            }
            [_, "targets"] if request.method == "PUT" => {
                let body = body(request, &["targets"], &[])?;
                let targets = Targets::from_json(body.get("targets").unwrap_or(&Json::Null))?;
                self.update_record(&account, id, "targets", targets.to_json()).map_err(http_error)?;
                Ok(Reply::json(200, targets.to_json()))
            }
            [_, "publish"] if request.method == "POST" => {
                let body = body(request, &["revision"], &[])?;
                let expected = text(&body, "revision")?;
                if expected != store.receipt().id
                    && !store
                        .history_limited(4096, http::MAX_RESPONSE_BYTES)
                        .map_err(|error| http_error(error.into()))?
                        .iter()
                        .any(|revision| revision.id == expected)
                {
                    return Err(Reply::error(404, "revision was not found"));
                }
                let publisher = self
                    .publisher
                    .as_ref()
                    .ok_or_else(|| Reply::error(503, "publication is not configured"))?;
                let (_, record) = self.record(&account, id).map_err(http_error)?;
                let targets = Targets::of_record(&record)
                    .map_err(|()| Reply::error(500, "invalid stored project metadata"))?;
                let platforms = targets.platforms();
                if platforms.is_empty() {
                    return Err(Reply::error(422, "choose at least one publish target"));
                }
                let files = store.read(Some(expected)).map_err(|error| http_error(error.into()))?;
                // The receipt names the outputs this publication was made for,
                // which its platforms alone do not tell apart (macOS app and package).
                let outputs = [("outputs".to_string(), targets.to_json())];
                publisher
                    .publish(&account.id, &files, &platforms, &outputs)
                    .map(|receipt| Reply::json(201, receipt))
            }
            [_]
            | [
                _,
                "history" | "export" | "export-link" | "export.zip" | "export-file" | "publish" | "targets",
            ]
            | [_, "revisions", _] => Err(Reply::error(405, "unsupported project method")),
            _ => Err(Reply::error(404, "unknown App endpoint")),
        }
    }

    fn cookie_name(&self) -> &'static str {
        match self.config.cookie_security {
            CookieSecurity::Secure => "__Host-desen_session",
            CookieSecurity::LoopbackDevelopment => "desen_local_session",
        }
    }

    fn cookie(&self, token: &str, expired: bool) -> String {
        let secure = if self.config.cookie_security == CookieSecurity::Secure { "; Secure" } else { "" };
        let age = if expired { 0 } else { self.config.session_lifetime_ms / 1000 };
        format!("{}={token}; Path=/; HttpOnly{secure}; SameSite=Strict; Max-Age={age}", self.cookie_name())
    }

    pub fn check_request(&self, request: &Request) -> Result<(), Reply> {
        if request.headers.get("host") != Some(&self.authority)
            || request.headers.get("origin").is_some_and(|origin| origin != &self.config.origin)
            || request
                .headers
                .get("sec-fetch-site")
                .is_some_and(|site| site != "same-origin" && site != "none")
        {
            return Err(Reply::error(403, "foreign host or origin refused"));
        }
        if !request.target.starts_with('/')
            || request.target.contains(['?', '#', '%', '\\'])
            || request.target.bytes().any(|byte| byte <= 0x20 || byte >= 0x7f)
        {
            return Err(Reply::error(400, "invalid App request target"));
        }
        if !matches!(request.method.as_str(), "GET" | "POST" | "PUT") {
            return Err(Reply::error(405, "unsupported App method"));
        }
        if request.method != "GET" {
            if !request.headers.contains_key("origin")
                && request.headers.get("x-desen-client").is_none_or(|value| value != "native")
            {
                return Err(Reply::error(403, "a same-origin request or native client header is required"));
            }
            if !request.body.is_empty()
                && request.headers.get("content-type").is_none_or(|value| value != "application/json")
            {
                return Err(Reply::error(415, "App bodies use application/json"));
            }
        } else if !request.body.is_empty() {
            return Err(Reply::error(400, "GET has no request body"));
        }
        let limit = if request.target.ends_with("/login") { MAX_AUTH_BODY_BYTES } else { MAX_BODY_BYTES };
        if request.body.len() > limit {
            return Err(Reply::error(413, "App request body is too large"));
        }
        Ok(())
    }

    fn ai_callback<'a>(&'a self, request: &'a Request) -> Option<(&'a ai::http::Backend, &'a str)> {
        let backend = self.ai.as_ref()?;
        let path = backend.callback_path()?;
        let (target, query) = request.target.split_once('?').unwrap_or((&request.target, ""));
        (path.starts_with("/app/v1/ai/") && target == path).then_some((backend, query))
    }

    fn check_ai_callback(&self, request: &Request) -> Result<(), Reply> {
        if self.config.origin != "http://127.0.0.1:8000"
            || request.headers.get("host") != Some(&self.authority)
            || request.peer.is_some_and(|peer| !peer.is_loopback())
        {
            return Err(Reply::error(403, "loopback callback required"));
        }
        method(request, "GET")?;
        if request.target.len() > MAX_AUTH_BODY_BYTES {
            return Err(Reply::error(413, "sign-in callback is too large"));
        }
        if !request.body.is_empty()
            || request.headers.get("content-length").is_some_and(|value| value != "0")
            || request.target.contains(['#', '\\'])
            || request.target.bytes().any(|byte| byte <= 0x20 || byte >= 0x7f)
            || request.headers.get("sec-fetch-mode").is_some_and(|mode| mode != "navigate")
            || request.headers.get("sec-fetch-dest").is_some_and(|dest| dest != "document")
        {
            return Err(Reply::error(400, "invalid sign-in callback"));
        }
        Ok(())
    }

    fn account_root(&self, account: &Account) -> Result<PathBuf, Error> {
        storage::existing_directory(&self.root.join("accounts"))?;
        let root = self.root.join("accounts").join(&account.id);
        storage::directory(&root)?;
        storage::directory(&root.join("projects"))?;
        storage::directory(&root.join("metadata"))?;
        Ok(root)
    }

    fn project(&self, account: &Account, id: &str) -> Result<(String, PathBuf), Error> {
        if !storage::identifier(id) {
            return Err(Error::Missing);
        }
        let root = self.account_root(account)?;
        let bytes =
            storage::read(&root.join("metadata").join(format!("{id}.json")), 4096).map_err(|error| {
                if matches!(&error, Error::Io(error) if error.kind() == std::io::ErrorKind::NotFound) {
                    Error::Missing
                } else {
                    error
                }
            })?;
        let value = storage::parse(&bytes)?;
        let name = match value.get("name") {
            Some(Json::String(name)) => name.clone(),
            _ => return Err(Error::Invalid("invalid stored project metadata".into())),
        };
        let location = root.join("projects").join(id);
        storage::existing_directory(&location)?;
        Ok((name, location))
    }

    /// The project's record: its name, and the deployment data kept with it
    /// (its publish targets).
    fn record(&self, account: &Account, id: &str) -> Result<(PathBuf, Json), Error> {
        self.project(account, id)?;
        let path = self.account_root(account)?.join("metadata").join(format!("{id}.json"));
        let record = storage::parse(&storage::read(&path, 4096)?)?;
        Ok((path, record))
    }

    /// Replaces one member of the project's record; the caller holds the
    /// project lock.
    fn update_record(&self, account: &Account, id: &str, key: &str, value: Json) -> Result<(), Error> {
        let (path, record) = self.record(account, id)?;
        let Json::Object(mut members) = record else {
            return Err(Error::Invalid("invalid stored project metadata".into()));
        };
        match members.iter_mut().find(|(name, _)| name == key) {
            Some((_, slot)) => *slot = value,
            None => members.push((key.into(), value)),
        }
        storage::replace_file(&path, Json::Object(members).to_text().as_bytes())
    }

    fn projects(&self, account: &Account) -> Result<Vec<Json>, Error> {
        let root = self.account_root(account)?;
        let mut ids = Vec::new();
        for entry in std::fs::read_dir(root.join("metadata"))? {
            let entry = entry?;
            if let Some(id) = entry.file_name().to_str().and_then(|name| name.strip_suffix(".json"))
                && storage::identifier(id)
            {
                ids.push(id.to_owned());
            }
            if ids.len() > MAX_PROJECT_LIST_ENTRIES {
                return Err(Error::Limit);
            }
        }
        ids.sort();
        ids.into_iter()
            .map(|id| {
                let (name, location) = self.project(account, &id)?;
                let store = Store::open(location)?;
                Ok(project_json(&id, &name, store.receipt()))
            })
            .collect()
    }

    fn create_project(&self, account: &Account, request: &Request, time_ms: u64) -> Result<Json, Reply> {
        let body = body(request, &["name", "files"], &[])?;
        let name = text(&body, "name")?;
        if name.trim().is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
            return Err(Reply::error(422, "project name must be 1 to 256 visible bytes"));
        }
        let files = decode_files(body.get("files").unwrap_or(&Json::Null))?;
        ensure_snapshot_size(&files)?;
        let id = storage::random_identifier().map_err(http_error)?;
        let root = self.account_root(account).map_err(http_error)?;
        let location = root.join("projects").join(&id);
        storage::new_directory(&location).map_err(http_error)?;
        let store = Store::create(&location, "desen.package", &files, time_ms)
            .map_err(|error| http_error(error.into()))?;
        let meta = Json::Object(vec![("name".into(), Json::String(name.into()))]).to_text();
        storage::create_file(&root.join("metadata").join(format!("{id}.json")), meta.as_bytes())
            .map_err(http_error)?;
        Ok(project_json(&id, name, store.receipt()))
    }
}

fn registry_base_url(value: &str) -> Result<String, Error> {
    let (scheme, after) = value
        .split_once("://")
        .ok_or_else(|| Error::Invalid("registry URL needs a scheme and host".into()))?;
    let (authority, path) = after.split_once('/').unwrap_or((after, ""));
    Config::new(&format!("{scheme}://{authority}")).validate()?;
    if !path.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'/' | b'.' | b'-' | b'_' | b'~' | b'%')
    }) {
        return Err(Error::Invalid(
            "registry base URL must not contain credentials, query, fragment or shell characters".into(),
        ));
    }
    let mut bytes = path.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%'
            && !(bytes.next().is_some_and(|byte| byte.is_ascii_hexdigit())
                && bytes.next().is_some_and(|byte| byte.is_ascii_hexdigit()))
        {
            return Err(Error::Invalid("registry URL has an invalid percent escape".into()));
        }
    }
    Ok(format!("{}/", value.trim_end_matches('/')))
}

fn method(request: &Request, expected: &str) -> Result<(), Reply> {
    if request.method == expected { Ok(()) } else { Err(Reply::error(405, "unsupported App method")) }
}

fn body(request: &Request, required: &[&str], optional: &[&str]) -> Result<Json, Reply> {
    let value = storage::parse(&request.body).map_err(|_| Reply::error(400, "invalid JSON body"))?;
    let Json::Object(members) = &value else {
        return Err(Reply::error(400, "request body must be an object"));
    };
    if required.iter().any(|key| members.iter().filter(|(name, _)| name == key).count() != 1)
        || members
            .iter()
            .any(|(name, _)| !required.contains(&name.as_str()) && !optional.contains(&name.as_str()))
    {
        return Err(Reply::error(400, "unexpected or missing request fields"));
    }
    Ok(value)
}

fn text<'a>(value: &'a Json, name: &str) -> Result<&'a str, Reply> {
    match value.get(name) {
        Some(Json::String(text)) => Ok(text),
        _ => Err(Reply::error(400, &format!("{name} must be text"))),
    }
}

fn optional_text<'a>(value: &'a Json, name: &str) -> Result<Option<&'a str>, Reply> {
    match value.get(name) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(text)) => Ok(Some(text)),
        _ => Err(Reply::error(400, &format!("{name} must be text"))),
    }
}

fn file_entries(value: &Json) -> Result<Vec<(&String, &Json)>, Reply> {
    let Json::Object(entries) = value else {
        return Err(Reply::error(400, "files must be a map"));
    };
    let envelope = entries.len() == 2
        && entries.iter().filter(|(name, _)| name == "source").count() == 1
        && entries.iter().filter(|(name, _)| name == "assets").count() == 1
        && entries.iter().all(|(kind, value)| matches!(value, Json::Object(fields) if fields.iter().all(|(_, value)| {
            matches!((kind.as_str(), value), ("source", Json::String(_) | Json::Null) | ("assets", Json::Object(_) | Json::Null))
        })));
    Ok(if envelope {
        let mut combined = Vec::new();
        for (kind, map) in entries {
            let Json::Object(files) = map else {
                return Err(Reply::error(400, "source and assets must be maps"));
            };
            for (path, value) in files {
                if matches!(value, Json::Null) {
                    continue;
                }
                if !matches!(
                    (kind.as_str(), value),
                    ("source", Json::String(_)) | ("assets", Json::Object(_))
                ) {
                    return Err(Reply::error(
                        400,
                        "source files must be text and assets must be file objects",
                    ));
                }
                combined.push((path, value));
            }
        }
        combined
    } else {
        entries.iter().map(|(path, value)| (path, value)).collect()
    })
}

pub fn decode_files(value: &Json) -> Result<Files, Reply> {
    let entries = file_entries(value)?;
    if entries.len() > MAX_PROJECT_FILES {
        return Err(Reply::error(413, "too many project files"));
    }
    let mut files = BTreeMap::new();
    let mut total = 0usize;
    for (path, value) in entries {
        desen_store::validate_path(path).map_err(|_| Reply::error(400, "invalid project file path"))?;
        if path.len() > 4096 {
            return Err(Reply::error(400, "project file path is too long"));
        }
        let bytes = match value {
            Json::String(source) => {
                if total.saturating_add(path.len()).saturating_add(source.len()) > MAX_PROJECT_BYTES {
                    return Err(Reply::error(413, "project exceeds the size limit"));
                }
                source.as_bytes().to_vec()
            }
            Json::Object(fields) => {
                if !file_fields(fields) {
                    return Err(Reply::error(400, "file needs name, type and data"));
                }
                text(value, "name")?;
                text(value, "type")?;
                let data = text(value, "data")?;
                if data.len() > MAX_PROJECT_BYTES.div_ceil(3) * 4 {
                    return Err(Reply::error(413, "project file is too large"));
                }
                base64::decode(data).ok_or_else(|| Reply::error(400, "invalid file base64"))?
            }
            _ => return Err(Reply::error(400, "file must be text or a file object")),
        };
        total = total.saturating_add(path.len()).saturating_add(bytes.len());
        if total > MAX_PROJECT_BYTES {
            return Err(Reply::error(413, "project exceeds the size limit"));
        }
        if files.insert(path.clone(), bytes).is_some() {
            return Err(Reply::error(400, "project file path repeats"));
        }
    }
    desen_store::validate_files(&files).map_err(|_| Reply::error(400, "invalid project file tree"))?;
    Ok(files)
}

fn file_fields(fields: &[(String, Json)]) -> bool {
    fields.len() == 3
        && ["name", "type", "data"]
            .iter()
            .all(|key| fields.iter().filter(|(name, _)| name == key).count() == 1)
}

pub fn encode_files(files: &Files) -> Json {
    Json::Object(
        files
            .iter()
            .map(|(path, bytes)| {
                (
                    path.clone(),
                    file_json(path.rsplit('/').next().unwrap_or(path), "application/octet-stream", bytes),
                )
            })
            .collect(),
    )
}

fn file_json(name: &str, mime_type: &str, bytes: &[u8]) -> Json {
    Json::Object(vec![
        ("name".into(), Json::String(name.into())),
        ("type".into(), Json::String(mime_type.into())),
        ("data".into(), Json::String(base64::encode(bytes))),
    ])
}

fn export_filename(name: &str, id: &str) -> String {
    let mut filename = name
        .trim_matches(|ch: char| ch == '.' || ch.is_whitespace())
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '-'
            } else {
                ch
            }
        })
        .collect::<String>();
    if filename.is_empty() {
        filename.push_str(id);
    }
    // Reserve the extension within a 255-byte filename component.
    if filename.len() > 251 {
        let mut end = 251;
        while !filename.is_char_boundary(end) {
            end -= 1;
        }
        filename.truncate(end);
    }
    let end = filename.trim_end_matches(|ch: char| ch == '.' || ch.is_whitespace()).len();
    filename.truncate(end);
    let stem = filename.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let serial = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")).is_some_and(|number| {
        matches!(number, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
    });
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || serial {
        if filename.len() == 251 {
            let _ = filename.pop();
        }
        filename.insert(0, '_');
    }
    filename.push_str(".zip");
    filename
}

fn ensure_snapshot_size(files: &Files) -> Result<(), Reply> {
    if encode_files(files).to_text().len().saturating_add(2048) > http::MAX_RESPONSE_BYTES {
        return Err(Reply::error(413, "project snapshot exceeds the response size limit"));
    }
    Ok(())
}

fn project_json(id: &str, name: &str, revision: &Revision) -> Json {
    Json::Object(vec![
        ("id".into(), Json::String(id.into())),
        ("name".into(), Json::String(name.into())),
        ("revision".into(), Json::String(revision.id.clone())),
        ("time_ms".into(), Json::Number(revision.time_ms as f64)),
    ])
}

fn revision_json(revision: &Revision) -> Json {
    let mut fields = vec![
        ("id".into(), Json::String(revision.id.clone())),
        ("time_ms".into(), Json::Number(revision.time_ms as f64)),
    ];
    if let Some(parent) = &revision.parent {
        fields.push(("parent".into(), Json::String(parent.clone())));
    }
    if let Some(label) = &revision.label {
        fields.push(("label".into(), Json::String(label.clone())));
    }
    Json::Object(fields)
}

fn snapshot(id: &str, name: &str, store: &Store, revision: Option<&str>) -> Result<Reply, Reply> {
    let receipt = if let Some(id) = revision {
        store
            .history_limited(4096, http::MAX_RESPONSE_BYTES)
            .map_err(|error| http_error(error.into()))?
            .into_iter()
            .find(|revision| revision.id == id)
            .ok_or_else(|| Reply::error(404, "revision was not found"))?
    } else {
        store.receipt().clone()
    };
    let Json::Object(mut fields) = project_json(id, name, &receipt) else {
        return Err(Reply::error(500, "invalid project metadata"));
    };
    let files = store.read(Some(&receipt.id)).map_err(|error| http_error(error.into()))?;
    fields.push(("files".into(), encode_files(&files)));
    Ok(Reply::json(200, Json::Object(fields)))
}

fn http_error(error: Error) -> Reply {
    match error {
        Error::Invalid(message) => Reply::error(422, &message),
        Error::Limit => Reply::error(413, "project list exceeds the response entry limit"),
        Error::Missing => Reply::error(404, "project was not found"),
        Error::Store(desen_store::Error::Conflict { .. }) => {
            Reply::error(409, "project changed since it was opened")
        }
        Error::Store(desen_store::Error::Limit) => {
            Reply::error(413, "project history exceeds the response size limit")
        }
        _ => Reply::error(500, "project storage is unavailable"),
    }
}

fn timestamp() -> Result<u64, Error> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|time| u64::try_from(time.as_millis()).ok())
        .ok_or_else(|| Error::Invalid("server clock is out of range".into()))
}

fn zip_reply(store: &Store, filename: &str) -> Result<Reply, Reply> {
    let bytes = store
        .export_zip_limited(http::MAX_RESPONSE_BYTES, 16_384)
        .map_err(|error| http_error(error.into()))?;
    Ok(zip_bytes_reply(bytes, filename))
}

fn zip_bytes_reply(bytes: Vec<u8>, filename: &str) -> Reply {
    let encoded = filename
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.') {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect::<String>();
    let ascii = filename.chars().map(|ch| if ch.is_ascii() { ch } else { '-' }).collect::<String>();
    Reply { status: 200, headers: Vec::new(), body: bytes }
        .with_header("Content-Type", "application/zip".into())
        .with_header(
            "Content-Disposition",
            format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}"),
        )
}
