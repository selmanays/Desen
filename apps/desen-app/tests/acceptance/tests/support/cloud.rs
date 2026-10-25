//! Development host for ordinary authenticated App HTTP requests.
//! No TCP listener or authored account state is involved.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use desen_app_server::http::{Reply, Request};
use desen_app_server::{App, Config, encode_files};
use desen_core::base::archive::Archive;
use desen_core::base::json::{self, Json};
use desen_frame::{
    DataPart, DataReply, Header, HttpBody, HttpMethod, HttpRequest, MessageBody, ReplyValue,
    Request as FrameRequest, Response, ResponsePart,
};
use desen_store::Files;

pub const ORIGIN: &str = "https://app.fixture.test";
pub const EMAIL: &str = "fixture@example.test";
pub const PASSWORD: &str = "test fixture password with spaces";

pub struct Cloud {
    root: PathBuf,
    app: App,
    cookie: Option<String>,
    pub account: Json,
    pub project: Option<Json>,
    pub requests: Vec<HttpRequest>,
    pub downloads: Vec<(String, Vec<u8>)>,
    /// Requests whose URL ends with one of these wait unanswered until
    /// released, as a slow network keeps them.
    pub hold: Vec<String>,
    held: Vec<HttpRequest>,
    trace_accounts: Vec<String>,
    trace_projects: Vec<String>,
    trace_times: BTreeSet<String>,
    trace_downloads: Vec<String>,
}

impl Cloud {
    /// Provision a private scratch account and authenticate through the real API.
    pub fn new() -> Self {
        Self::with_registry_url("https://registry.fixture.test/")
    }

    pub fn with_registry_url(registry_url: &str) -> Self {
        Self::authenticate(Self::anonymous_with_registry(registry_url))
    }

    pub fn with_ai_backend(backend: desen_app_server::ai::http::Backend) -> Self {
        Self::authenticate(Self::anonymous_with_services("https://registry.fixture.test/", Some(backend)))
    }

    fn authenticate(mut cloud: Self) -> Self {
        let reply = cloud.api(
            "POST",
            "/app/v1/login",
            Json::Object(vec![
                ("email".into(), Json::String(EMAIL.into())),
                ("password".into(), Json::String(PASSWORD.into())),
            ]),
        );
        assert_eq!(reply.status, 200);
        cloud.account = json::parse_bytes(&reply.body).unwrap();
        cloud
    }

    /// Provision an account without a session, so the designed login can be exercised.
    pub fn anonymous() -> Self {
        Self::anonymous_with_registry("https://registry.fixture.test/")
    }

    pub fn create_account(&self, email: &str, name: &str, password: &str) -> Json {
        App::create_account(&self.root, email, name, password).unwrap()
    }

    fn anonymous_with_registry(registry_url: &str) -> Self {
        Self::anonymous_with_services(registry_url, None)
    }

    fn anonymous_with_services(
        registry_url: &str,
        backend: Option<desen_app_server::ai::http::Backend>,
    ) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let root = std::env::temp_dir().join(format!(
            "desen-cloud-fixture-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut app = App::open(&root, Config::new(ORIGIN))
            .unwrap()
            .with_registry(desen_registry_for(&root), registry_url)
            .unwrap();
        if let Some(backend) = backend {
            app = app.with_ai_backend(backend);
        }
        App::create_account(&root, EMAIL, "Fixture", PASSWORD).unwrap();
        Self {
            root,
            app,
            cookie: None,
            account: Json::Null,
            project: None,
            requests: Vec::new(),
            downloads: Vec::new(),
            hold: Vec::new(),
            held: Vec::new(),
            trace_accounts: Vec::new(),
            trace_projects: Vec::new(),
            trace_times: BTreeSet::new(),
            trace_downloads: Vec::new(),
        }
    }

    pub fn seed(&mut self, archive: &[u8], name: &str) -> Json {
        let files = Archive::read(archive)
            .unwrap()
            .into_entries()
            .into_iter()
            .map(|entry| (entry.path, entry.bytes))
            .collect::<Files>();
        let reply = self.api(
            "POST",
            "/app/v1/projects",
            Json::Object(vec![
                ("name".into(), Json::String(name.into())),
                ("files".into(), encode_files(&files)),
            ]),
        );
        assert_eq!(reply.status, 201, "{}", String::from_utf8_lossy(&reply.body));
        let project = json::parse_bytes(&reply.body).unwrap();
        self.project = Some(project.clone());
        project
    }

    pub fn api(&mut self, method: &str, target: &str, body: Json) -> Reply {
        let body = if body == Json::Null { Vec::new() } else { body.to_text().into_bytes() };
        let mut headers = BTreeMap::from([
            ("host".into(), "app.fixture.test".into()),
            ("origin".into(), ORIGIN.into()),
            ("content-type".into(), "application/json".into()),
        ]);
        if let Some(cookie) = &self.cookie {
            headers.insert("cookie".into(), cookie.clone());
        }
        let request = Request {
            method: method.into(),
            target: target.into(),
            headers,
            body,
            peer: Some(std::net::Ipv4Addr::LOCALHOST.into()),
        };
        let reply = self.app.handle(&request);
        self.remember_trace_metadata(target, &reply);
        self.remember_cookie(&reply);
        reply
    }

    /// Convert the emitted protocol HTTP request into the same backend handler
    /// a TLS proxy calls, then return ordinary HTTP response protocol parts.
    pub fn respond(&mut self, request: &HttpRequest) -> Vec<Response> {
        assert!(request.credentials.is_empty(), "fixture has no operator credentials");
        let target = request.url.strip_prefix(ORIGIN).expect("the fixture API origin");
        assert!(target.starts_with('/'));
        let method = match request.method {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
        };
        let mut headers = request
            .headers
            .iter()
            .map(|header| (header.name.to_ascii_lowercase(), header.value.clone()))
            .collect::<BTreeMap<_, _>>();
        headers.insert("host".into(), "app.fixture.test".into());
        headers.insert("origin".into(), ORIGIN.into());
        if request.cookies
            && let Some(cookie) = &self.cookie
        {
            headers.insert("cookie".into(), cookie.clone());
        }
        let body = match &request.body {
            None => Vec::new(),
            Some(HttpBody::Bytes(bytes)) => bytes.clone(),
            Some(HttpBody::Multipart(_)) => panic!("the App API uses JSON requests"),
        };
        let reply = self.app.handle(&Request {
            method: method.into(),
            target: target.into(),
            headers,
            body,
            peer: Some(std::net::Ipv4Addr::LOCALHOST.into()),
        });
        self.remember_trace_metadata(target, &reply);
        self.remember_cookie(&reply);
        self.requests.push(request.clone());
        let mut headers =
            reply.headers.into_iter().map(|(name, value)| Header { name, value }).collect::<Vec<_>>();
        if !headers.iter().any(|header| header.name.eq_ignore_ascii_case("content-type")) {
            headers.push(Header { name: "Content-Type".into(), value: "application/json".into() });
        }
        vec![
            Response { request: request.id, part: ResponsePart::Head { status: reply.status, headers } },
            Response { request: request.id, part: ResponsePart::Chunk { bytes: reply.body } },
            Response { request: request.id, part: ResponsePart::End },
        ]
    }

    pub fn respond_request(&mut self, request: &FrameRequest) -> Vec<MessageBody> {
        match request {
            FrameRequest::Http(request)
                if self.hold.iter().any(|end| request.url.ends_with(end.as_str())) =>
            {
                self.held.push(request.clone());
                Vec::new()
            }
            FrameRequest::Http(request) if request.url.starts_with(&format!("{ORIGIN}/")) => {
                self.respond(request).into_iter().map(MessageBody::Response).collect()
            }
            FrameRequest::FileSave { id, name, content: None, url: Some(url) } => {
                let target = url.strip_prefix(ORIGIN).expect("the fixture download origin");
                let reply = self.app.handle(&Request {
                    method: "GET".into(),
                    target: target.into(),
                    headers: BTreeMap::from([("host".into(), "app.fixture.test".into())]),
                    body: Vec::new(),
                    peer: Some(std::net::Ipv4Addr::LOCALHOST.into()),
                });
                assert_eq!(reply.status, 200, "the URL save sends no session cookie");
                self.downloads.push((name.clone(), reply.body));
                vec![MessageBody::Data(DataReply {
                    request: *id,
                    part: DataPart::End { value: ReplyValue::None },
                })]
            }
            FrameRequest::FileSave { id, name, content: Some(content), url: None } => {
                self.downloads.push((name.clone(), content.clone()));
                vec![MessageBody::Data(DataReply {
                    request: *id,
                    part: DataPart::End { value: ReplyValue::None },
                })]
            }
            _ => Vec::new(),
        }
    }

    /// Takes one unanswered request without running the backend. A test may
    /// then execute it and lose its response while other host work continues.
    pub fn take_held_ending(&mut self, end: &str) -> Option<HttpRequest> {
        let index = self.held.iter().position(|request| request.url.ends_with(end))?;
        Some(self.held.remove(index))
    }

    /// The answers of the held requests, as the backend gives them now.
    pub fn release(&mut self) -> Vec<MessageBody> {
        self.release_ending("")
    }

    /// The answers of the held requests whose URL ends with `end`; the
    /// others stay held.
    pub fn release_ending(&mut self, end: &str) -> Vec<MessageBody> {
        let (now, later) =
            std::mem::take(&mut self.held).into_iter().partition::<Vec<_>, _>(|r| r.url.ends_with(end));
        self.held = later;
        now.iter().flat_map(|request| self.respond(request)).map(MessageBody::Response).collect()
    }

    /// Only the trace substitutes observed backend metadata. Responses and
    /// runtime state retain their real identities and timestamps; distinct
    /// identities retain distinct, repeatable labels in request and node IDs.
    pub fn canonical_debug(&self, text: &str) -> String {
        let mut text = text.to_string();
        for (ids, kind) in [(&self.trace_accounts, "account"), (&self.trace_projects, "project")] {
            for (index, id) in ids.iter().enumerate() {
                text = text.replace(id, &format!("<fixture-{kind}-id-{}>", index + 1));
            }
        }
        for (index, url) in self.trace_downloads.iter().enumerate() {
            text = text.replace(url, &format!("<fixture-download-url-{}>", index + 1));
        }
        replace_metadata_numbers(&text, &self.trace_times)
    }

    fn remember_trace_metadata(&mut self, target: &str, reply: &Reply) {
        if !(200..300).contains(&reply.status) {
            return;
        }
        let Ok(value) = json::parse_bytes(&reply.body) else { return };
        if target.ends_with("/export-link")
            && let Some(Json::String(url)) = value.get("url")
            && !self.trace_downloads.contains(url)
        {
            self.trace_downloads.push(url.clone());
        }
        if matches!(target, "/app/v1/login" | "/app/v1/current-user") {
            remember_id(&mut self.trace_accounts, &value);
        } else if target == "/app/v1/projects" {
            match &value {
                Json::Array(projects) => {
                    for project in projects {
                        self.remember_project(project);
                    }
                }
                _ => self.remember_project(&value),
            }
        } else if let Some(path) = target.strip_prefix("/app/v1/projects/") {
            let parts = path.split('/').collect::<Vec<_>>();
            match parts.as_slice() {
                [_] | [_, "revisions", _] => self.remember_project(&value),
                [_, "history"] => {
                    if let Json::Array(revisions) = &value {
                        for revision in revisions {
                            self.remember_time(revision);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn remember_project(&mut self, project: &Json) {
        remember_id(&mut self.trace_projects, project);
        self.remember_time(project);
    }

    fn remember_time(&mut self, record: &Json) {
        if let Some(Json::Number(time)) = record.get("time_ms") {
            self.trace_times.insert(Json::Number(*time).to_text());
            self.trace_times.insert(format!("{time:?}"));
        }
    }

    fn remember_cookie(&mut self, reply: &Reply) {
        if let Some((_, value)) =
            reply.headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
        {
            let cookie = value.split(';').next().unwrap();
            self.cookie = (!cookie.ends_with('=')).then(|| cookie.into());
        }
    }
}

fn remember_id(ids: &mut Vec<String>, record: &Json) {
    if let Some(Json::String(id)) = record.get("id")
        && !ids.contains(id)
    {
        ids.push(id.clone());
    }
}

fn replace_metadata_numbers(text: &str, times: &BTreeSet<String>) -> String {
    let prefixes =
        ["(\"time_ms\", Number(", "\"time_ms\": Number(", "\\\"time_ms\\\":", "\"time_ms\":", "time_ms: "];
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut at = 0;
    let mut copied = 0;
    while at < bytes.len() {
        let Some(prefix) = prefixes.iter().find(|prefix| bytes[at..].starts_with(prefix.as_bytes())) else {
            at += 1;
            continue;
        };
        let start = at + prefix.len();
        let end = start
            + bytes[start..]
                .iter()
                .take_while(|&&byte| {
                    byte.is_ascii_digit() || matches!(byte, b'.' | b'e' | b'E' | b'+' | b'-')
                })
                .count();
        if times.contains(&text[start..end]) {
            out.push_str(&text[copied..start]);
            out.push_str("<fixture-save-time>");
            copied = end;
        }
        at = end;
    }
    out.push_str(&text[copied..]);
    out
}

impl Drop for Cloud {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn desen_registry_for(root: &std::path::Path) -> desen_registry::Registry {
    desen_registry::Registry::open(root.join("registry")).unwrap()
}

/// Binding routes belong to this development host; identity comes from the
/// runtime package. They contain no password, cookie or registry operator key.
pub fn bindings(archive: &[u8]) -> Option<Vec<u8>> {
    let files = Archive::read(archive)
        .unwrap()
        .into_entries()
        .into_iter()
        .map(|entry| (entry.path, entry.bytes))
        .collect::<Vec<_>>();
    let (package, _) = desen_core::syntax::parse_package(&files);
    let package = package.unwrap();
    let contract = package.contract.as_ref()?;
    if !contract.actions.iter().any(|action| action.name == "current-user") {
        return None;
    }
    let routes = [
        ("current-user", "get", "/app/v1/current-user"),
        ("login", "post", "/app/v1/login"),
        ("logout", "post", "/app/v1/logout"),
        ("projects", "get", "/app/v1/projects"),
        ("create-project", "post", "/app/v1/projects"),
        ("open-project", "get", "/app/v1/projects/{project}"),
        ("save-project", "put", "/app/v1/projects/{project}"),
        ("project-history", "get", "/app/v1/projects/{project}/history"),
        ("read-revision", "get", "/app/v1/projects/{project}/revisions/{revision}"),
        ("export-project", "get", "/app/v1/projects/{project}/export-link"),
        ("publish", "post", "/app/v1/projects/{project}/publish"),
        ("publish-targets", "get", "/app/v1/projects/{project}/targets"),
        ("set-publish-targets", "put", "/app/v1/projects/{project}/targets"),
        ("publication-archive", "get", "/app/v1/publications/{owner}/{name}/{version}/archive-file"),
        ("ai-providers", "get", "/app/v1/ai/providers"),
        ("ai-connections", "get", "/app/v1/ai/connections"),
        ("ai-usage", "get", "/app/v1/ai/usage"),
        ("ai-auth-start", "post", "/app/v1/ai/auth"),
        ("ai-auth-status", "post", "/app/v1/ai/auth/{login}/status"),
        ("ai-auth-cancel", "post", "/app/v1/ai/auth/{login}/cancel"),
        ("ai-disconnect", "post", "/app/v1/ai/connections/{connection}/disconnect"),
        ("ai-start", "post", "/app/v1/ai/designs"),
        ("ai-status", "post", "/app/v1/ai/designs/{job}/status"),
        ("ai-applied", "post", "/app/v1/ai/designs/{job}/applied"),
        ("ai-cancel", "post", "/app/v1/ai/designs/{job}/cancel"),
        ("ai-release", "post", "/app/v1/ai/designs/{job}/release"),
        ("ai-editor-open", "post", "/app/v1/ai/editors"),
        ("ai-editor-renew", "post", "/app/v1/ai/editors/{editor}/renew"),
        ("ai-editor-close", "post", "/app/v1/ai/editors/{editor}/close"),
    ];
    let actions = routes
        .into_iter()
        .filter(|(name, _, _)| contract.actions.iter().any(|action| action.name == *name))
        .map(|(name, method, route)| {
            let action = contract.actions.iter().find(|action| action.name == name).unwrap();
            let statuses = [
                ("invalid-input", if name.starts_with("ai-") { vec![400., 409.] } else { vec![400., 422.] }),
                ("unauthorized", vec![401.]),
                ("forbidden", vec![403.]),
                ("not-found", vec![404.]),
                ("too-large", vec![413.]),
                ("rate-limited", vec![429.]),
                ("unavailable", if name.starts_with("ai-") { vec![502., 503., 504.] } else { vec![503.] }),
            ];
            let declared =
                action.options.iter().find(|(key, _)| key == "errors").and_then(|(_, member)| match &member
                    .value
                {
                    desen_core::value::Value::List(values) => Some(values),
                    _ => None,
                });
            let errors = statuses
                .into_iter()
                .filter(|(name, _)| {
                    declared.is_some_and(|values| {
                        values.iter().any(|value| value == &desen_core::value::Value::symbol(name))
                    })
                })
                .map(|(name, statuses)| {
                    (name.into(), Json::Array(statuses.into_iter().map(Json::Number).collect()))
                })
                .collect();
            let mut fields =
                vec![(method.into(), Json::String(route.into())), ("errors".into(), Json::Object(errors))];
            if action.params.iter().any(|param| param.name == "preference") {
                fields.push((
                    "params".into(),
                    Json::Object(vec![("preference".into(), Json::String("header:Prefer".into()))]),
                ));
            }
            (name.into(), Json::Object(fields))
        })
        .collect();
    Some(
        Json::Object(vec![
            ("desen".into(), Json::Number(1.)),
            ("package".into(), Json::String(format!("{}/{}", package.manifest.owner, package.manifest.name))),
            ("api".into(), Json::String(ORIGIN.into())),
            ("cookies".into(), Json::Bool(true)),
            ("actions".into(), Json::Object(actions)),
        ])
        .to_text()
        .into_bytes(),
    )
}
