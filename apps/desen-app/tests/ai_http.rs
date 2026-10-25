//! Authenticated App HTTP bindings with an explicitly test-only provider.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

use desen_app_server::ai::http::{
    Availability, Backend, Connection, EditorLimits, Factory, Model, ProviderStatus,
};
use desen_app_server::ai::{
    EditorLease, Failure, FailureKind, Generation, Limits, Provider, ProviderEvent, Transport,
};
use desen_app_server::http::{Reply, Request};
use desen_app_server::{App, Config};
use desen_core::base::{
    base64,
    json::{self, Json},
};
use desen_core::binding::{Adapter, Method};
use desen_core::eval::package_map::{package_value, written_value};
use desen_core::syntax::{document::Content, read_folder};
use desen_core::value::Value;

static NEXT: AtomicU64 = AtomicU64::new(1);
const PASSWORD: &str = "fixture password with spaces";
const ORIGIN: &str = "https://app.example.test";
const REVISION: &str = "live-editor-17";
const MANIFEST: &str =
    "desen 1\n\npackage acme/ai-http\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const PAGE: &str = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  state.local: { $count = 0 }\n  structure.screen: true\n\n  // Keep the human note.\n  thing label\n    content.text.value: \"Before\"\n";

#[derive(Default)]
struct Control {
    factory_calls: AtomicUsize,
    cancelled: AtomicUsize,
    observe_cancellation: AtomicBool,
    observed_cancellation: AtomicUsize,
    entered_count: AtomicUsize,
    block_next_authorization: AtomicBool,
    block_next_factory: AtomicBool,
    factory_entered: AtomicBool,
    authorization_entered: AtomicBool,
    authorization_released: Mutex<bool>,
    authorization_wake: Condvar,
    entered: Mutex<bool>,
    released: Mutex<bool>,
    wake: Condvar,
    snapshots: Mutex<Vec<Json>>,
    catalog: Mutex<Option<Vec<Connection>>>,
    quotas: Mutex<Vec<desen_app_server::ai::quota::Account>>,
    quota_failure: Mutex<Option<Failure>>,
    quota_calls: AtomicUsize,
    block_next_quota: AtomicBool,
    quota_entered: AtomicBool,
    results: Mutex<Vec<Json>>,
    /// The events of the next transport, instead of one edit and completion.
    script: Mutex<Option<Vec<ProviderEvent>>>,
}

impl Control {
    fn release(&self) {
        *self.released.lock().unwrap() = true;
        self.release_authorization();
        self.wake.notify_all();
    }

    fn release_authorization(&self) {
        *self.authorization_released.lock().unwrap() = true;
        self.authorization_wake.notify_all();
    }

    fn release_for_cleanup(&self) {
        // Cleanup must still wake every worker when an assertion or a worker
        // has poisoned a lock, without masking the original test failure.
        *self.released.lock().unwrap_or_else(|error| error.into_inner()) = true;
        *self.authorization_released.lock().unwrap_or_else(|error| error.into_inner()) = true;
        self.wake.notify_all();
        self.authorization_wake.notify_all();
    }

    fn wait_until(&self, condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !condition() {
            assert!(Instant::now() < deadline, "AI worker did not reach the expected state");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

struct TestFactory {
    accounts: Vec<String>,
    blocked: bool,
    control: Arc<Control>,
}

impl Factory for TestFactory {
    fn quotas(
        &self,
        context: &desen_app_server::ai::accounts::AuthContext,
    ) -> Result<Vec<desen_app_server::ai::quota::Account>, Failure> {
        context.require_active()?;
        if !self.accounts.contains(&context.account) {
            return Err(Failure::new(FailureKind::Permission));
        }
        self.control.quota_calls.fetch_add(1, Ordering::Relaxed);
        if self.control.block_next_quota.swap(false, Ordering::AcqRel) {
            self.control.quota_entered.store(true, Ordering::Release);
            let mut released = self.control.authorization_released.lock().unwrap();
            while !*released {
                released = self.control.authorization_wake.wait(released).unwrap();
            }
        }
        if let Some(failure) = self.control.quota_failure.lock().unwrap().clone() {
            return Err(failure);
        }
        Ok(if context.account == self.accounts[0] {
            self.control.quotas.lock().unwrap().clone()
        } else {
            Vec::new()
        })
    }

    fn providers(&self, account: &str) -> Result<Vec<ProviderStatus>, Failure> {
        self.control.factory_calls.fetch_add(1, Ordering::Relaxed);
        if !self.accounts.iter().any(|id| id == account) {
            return Err(Failure::new(FailureKind::Permission));
        }
        Ok(vec![ProviderStatus { provider: Provider::ChatGpt, availability: Availability::Ready }])
    }

    fn connections(&self, account: &str) -> Result<Vec<Connection>, Failure> {
        self.control.factory_calls.fetch_add(1, Ordering::Relaxed);
        if !self.accounts.iter().any(|id| id == account) {
            return Err(Failure::new(FailureKind::Permission));
        }
        if let Some(catalog) = self.control.catalog.lock().unwrap().as_ref() {
            return Ok(catalog.clone());
        }
        Ok(vec![Connection {
            revoked: None,
            id: connection_for(account),
            label: "Fixture subscription".into(),
            provider: Provider::ChatGpt,
            models: vec![Model { id: "test-model".into(), label: "Fixture model".into() }],
        }])
    }

    fn transport(&self, account: &str, connection: &str) -> Result<Box<dyn Transport + Send>, Failure> {
        self.control.factory_calls.fetch_add(1, Ordering::Relaxed);
        if !self.accounts.iter().any(|id| id == account) || connection != connection_for(account) {
            return Err(Failure::new(FailureKind::Permission));
        }
        if self.control.block_next_factory.swap(false, Ordering::AcqRel) {
            self.control.factory_entered.store(true, Ordering::Release);
            let mut released = self.control.authorization_released.lock().unwrap();
            while !*released {
                released = self.control.authorization_wake.wait(released).unwrap();
            }
        }
        Ok(Box::new(ScriptedTransport {
            account: account.into(),
            blocked: self.blocked,
            control: self.control.clone(),
            events: self
                .control
                .script
                .lock()
                .unwrap()
                .take()
                .map_or_else(|| VecDeque::from([edit_event(), ProviderEvent::Completed]), VecDeque::from),
            generation: None,
        }))
    }
}

struct DefaultCatalogFactory(TestFactory);
impl Factory for DefaultCatalogFactory {
    fn providers(&self, account: &str) -> Result<Vec<ProviderStatus>, Failure> {
        self.0.providers(account)
    }
    fn transport(&self, account: &str, connection: &str) -> Result<Box<dyn Transport + Send>, Failure> {
        self.0.transport(account, connection)
    }
}

struct ScriptedTransport {
    account: String,
    blocked: bool,
    control: Arc<Control>,
    events: VecDeque<ProviderEvent>,
    generation: Option<CapturedGeneration>,
}

/// Own the actual begin inputs so the blocked test adapter can inspect the
/// public cancellation view after the borrowed begin call has returned.
struct CapturedGeneration {
    account: String,
    connection: String,
    model: String,
    prompt: String,
    snapshot: Json,
    scope: desen_core::authoring::WorkScope,
    authoring_revision: String,
    cancelled: Arc<AtomicBool>,
    auth_cancelled: Arc<AtomicBool>,
    auth_deadline: Instant,
    editor_lease: EditorLease,
}

impl CapturedGeneration {
    fn capture(generation: Generation<'_>) -> Self {
        Self {
            account: generation.account.into(),
            connection: generation.connection.into(),
            model: generation.model.into(),
            prompt: generation.prompt.into(),
            snapshot: generation.snapshot.clone(),
            scope: generation.scope,
            authoring_revision: generation.authoring_revision.into(),
            cancelled: generation.cancelled,
            auth_cancelled: generation.auth_cancelled,
            auth_deadline: generation.auth_deadline,
            editor_lease: generation.editor_lease,
        }
    }

    fn is_cancelled(&self) -> bool {
        Generation {
            account: &self.account,
            connection: &self.connection,
            model: &self.model,
            prompt: &self.prompt,
            snapshot: &self.snapshot,
            scope: self.scope.clone(),
            authoring_revision: &self.authoring_revision,
            cancelled: self.cancelled.clone(),
            auth_cancelled: self.auth_cancelled.clone(),
            auth_deadline: self.auth_deadline,
            editor_lease: self.editor_lease.clone(),
        }
        .is_cancelled()
    }
}

impl Transport for ScriptedTransport {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure> {
        if account != self.account || connection != connection_for(account) || model != "test-model" {
            return Err(Failure::new(FailureKind::Permission));
        }
        if self.control.block_next_authorization.swap(false, Ordering::AcqRel) {
            self.control.authorization_entered.store(true, Ordering::Release);
            let mut released = self.control.authorization_released.lock().unwrap();
            while !*released {
                released = self.control.authorization_wake.wait(released).unwrap();
            }
        }
        Ok(Provider::ChatGpt)
    }

    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        assert_eq!(generation.account, self.account);
        assert_eq!(generation.connection, connection_for(&self.account));
        assert_eq!(generation.model, "test-model");
        self.control.snapshots.lock().unwrap().push(generation.snapshot.clone());
        self.generation = Some(CapturedGeneration::capture(generation));
        Ok(())
    }

    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        if self.blocked && matches!(self.events.front(), Some(ProviderEvent::Completed)) {
            *self.control.entered.lock().unwrap() = true;
            self.control.entered_count.fetch_add(1, Ordering::Release);
            let mut released = self.control.released.lock().unwrap();
            while !*released {
                if self.control.observe_cancellation.load(Ordering::Acquire)
                    && self.generation.as_ref().is_some_and(CapturedGeneration::is_cancelled)
                {
                    self.control.observed_cancellation.fetch_add(1, Ordering::Release);
                    // A late terminal event must still be discarded by Jobs.
                    return Ok(Some(ProviderEvent::Completed));
                }
                released = self.control.wake.wait_timeout(released, Duration::from_millis(5)).unwrap().0;
            }
        }
        Ok(self.events.pop_front())
    }

    fn tool_result(&mut self, _: &str, response: &Json) -> Result<(), Failure> {
        self.control.results.lock().unwrap().push(response.clone());
        if let Some(ProviderEvent::ToolCall { request: Json::Object(fields), .. }) = self.events.front_mut()
            && let Some((_, expected)) = fields.iter_mut().find(|(name, _)| name == "expected_revision")
            && *expected == text("previous-response")
        {
            *expected =
                response.get("revision").cloned().expect("the actual session response has a revision");
        }
        Ok(())
    }

    fn cancel(&mut self) -> Result<(), Failure> {
        self.control.cancelled.fetch_add(1, Ordering::Release);
        Ok(())
    }
}

struct Fixture {
    path: PathBuf,
    app: Arc<App>,
    account: String,
    cookie: String,
    other_cookie: String,
    editor: String,
    other_editor: String,
    control: Arc<Control>,
}

impl Fixture {
    fn new(blocked: bool) -> Self {
        Self::configured(blocked, false, 2 << 20)
    }

    fn configured(blocked: bool, default_catalog: bool, bytes: usize) -> Self {
        let path = std::env::temp_dir().join(format!(
            "desen-ai-http-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        let app = App::open(&path, Config::new(ORIGIN)).unwrap();
        let a = App::create_account(&path, "ada@example.test", "Ada", PASSWORD).unwrap();
        let b = App::create_account(&path, "lin@example.test", "Lin", PASSWORD).unwrap();
        let account = field(&a, "id").to_string();
        let control = Arc::new(Control::default());
        let factory = TestFactory {
            accounts: vec![account.clone(), field(&b, "id").into()],
            blocked,
            control: control.clone(),
        };
        let factory: Arc<dyn Factory> =
            if default_catalog { Arc::new(DefaultCatalogFactory(factory)) } else { Arc::new(factory) };
        let backend = Backend::new(
            Limits { jobs: 4, jobs_per_scope: 2, steps: 32, bytes },
            EditorLimits { contexts: 8, contexts_per_session: 4, lease: Duration::from_secs(60) },
            factory,
        )
        .unwrap();
        let app = Arc::new(app.with_ai_backend(backend));
        let cookie = login(&app, "ada@example.test");
        let other_cookie = login(&app, "lin@example.test");
        let editor = open_editor(&app, &cookie);
        let other_editor = open_editor(&app, &other_cookie);
        Self { path, app, account, cookie, other_cookie, editor, other_editor, control }
    }

    fn start(&self) -> Json {
        let reply = self.app.handle(&request(
            "POST",
            "/app/v1/ai/designs",
            Some(&self.cookie),
            start(&self.account, &self.editor),
        ));
        assert_eq!(reply.status, 201, "{}", String::from_utf8_lossy(&reply.body));
        value(&reply)
    }

    fn status(&self, id: &str, cookie: &str, editor: &str, revision: &str) -> Reply {
        self.app.handle(&request(
            "POST",
            &format!("/app/v1/ai/designs/{id}/status"),
            Some(cookie),
            object(vec![("editor", text(editor)), ("revision", text(revision))]),
        ))
    }

    fn completed(&self, id: &str) -> Json {
        self.completed_as(id, &self.cookie, &self.editor)
    }

    fn completed_as(&self, id: &str, cookie: &str, editor: &str) -> Json {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let reply = self.status(id, cookie, editor, REVISION);
            assert_eq!(reply.status, 200);
            let status = value(&reply);
            match field(&status, "phase") {
                "completed" => return status,
                "queued" | "running" => {}
                _ => panic!("{}", status.to_text()),
            }
            assert!(Instant::now() < deadline, "AI HTTP job did not complete");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.control.release_for_cleanup();
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn open_editor(app: &App, cookie: &str) -> String {
    let reply = app.handle(&request("POST", "/app/v1/ai/editors", Some(cookie), object(Vec::new())));
    assert_eq!(reply.status, 201, "{}", String::from_utf8_lossy(&reply.body));
    let lease = value(&reply);
    assert!(matches!(lease.get("lease-ms"), Some(Json::Number(ms)) if *ms > 0.0));
    field(&lease, "id").into()
}

fn login(app: &App, email: &str) -> String {
    let reply = app.handle(&request(
        "POST",
        "/app/v1/login",
        None,
        object(vec![("email", text(email)), ("password", text(PASSWORD))]),
    ));
    assert_eq!(reply.status, 200);
    reply
        .headers
        .iter()
        .find(|(name, _)| name == "Set-Cookie")
        .unwrap()
        .1
        .split(';')
        .next()
        .unwrap()
        .to_string()
}

fn request(method: &str, target: &str, cookie: Option<&str>, body: Json) -> Request {
    let mut headers =
        BTreeMap::from([("host".into(), "app.example.test".into()), ("origin".into(), ORIGIN.into())]);
    if let Some(cookie) = cookie {
        headers.insert("cookie".into(), cookie.into());
    }
    let body = if body == Json::Null {
        Vec::new()
    } else {
        headers.insert("content-type".into(), "application/json".into());
        body.to_text().into_bytes()
    };
    Request {
        method: method.into(),
        target: target.into(),
        headers,
        body,
        peer: Some(std::net::Ipv4Addr::LOCALHOST.into()),
    }
}

fn connection_for(account: &str) -> String {
    format!("connection-{account}")
}
fn value(reply: &Reply) -> Json {
    json::parse_bytes(&reply.body).unwrap()
}
fn field<'a>(value: &'a Json, key: &str) -> &'a str {
    match value.get(key).unwrap() {
        Json::String(value) => value,
        _ => panic!("`{key}` is not text"),
    }
}
fn text(value: &str) -> Json {
    Json::String(value.into())
}
fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(name, value)| (name.into(), value)).collect())
}

fn files() -> Json {
    object(vec![
        (
            "source",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(PAGE)),
                (".private/note", text("never-send-to-provider")),
            ]),
        ),
        (
            "assets",
            object(vec![(
                "assets/images/mark.png",
                object(vec![
                    ("name", text("mark.png")),
                    ("type", text("image/png")),
                    ("data", text("AP8AgA==")),
                ]),
            )]),
        ),
    ])
}

fn start(account: &str, editor: &str) -> Json {
    object(vec![
        ("editor", text(editor)),
        ("connection", text(&connection_for(account))),
        ("model", text("test-model")),
        ("prompt", text("Update this design")),
        ("revision", text(REVISION)),
        ("files", files()),
        ("page", text("pages/home.dsn")),
        ("selection", text("pages/home.dsn#home/label")),
    ])
}

fn set(target: &str, source: &str) -> Json {
    object(vec![
        ("op", text("set")),
        ("target", text(target)),
        ("value", object(vec![("$desen", text(source))])),
    ])
}

fn edit_event() -> ProviderEvent {
    ProviderEvent::ToolCall {
        id: "generated-edit".into(),
        request: object(vec![
            ("api", Json::Number(1.0)),
            ("method", text("apply")),
            ("expected_revision", text("2")),
            (
                "commands",
                Json::Array(vec![
                    set("pages/home.dsn#home@layout.flow", "vertical"),
                    set("pages/home.dsn#home@state.local", "{ $count = 2 }"),
                    set("pages/home.dsn#home/label@content.text.value", "\"After\""),
                    set("pages/home.dsn#home/label@interaction.pointer.click", "increment $count"),
                ]),
            ),
        ]),
    }
}

#[test]
fn ai_http_authentication_and_origin_checks_run_before_the_provider_factory() {
    let fixture = Fixture::new(false);
    for (method, path, body) in [
        ("GET", "/app/v1/ai/providers", Json::Null),
        ("POST", "/app/v1/ai/designs", start(&fixture.account, &fixture.editor)),
    ] {
        assert_eq!(fixture.app.handle(&request(method, path, None, body)).status, 401);
    }
    let mut foreign = request("GET", "/app/v1/ai/providers", Some(&fixture.cookie), Json::Null);
    foreign.headers.insert("origin".into(), "https://foreign.example.test".into());
    assert_eq!(fixture.app.handle(&foreign).status, 403);
    let mut foreign = request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        start(&fixture.account, &fixture.editor),
    );
    foreign.headers.insert("host".into(), "foreign.example.test".into());
    assert_eq!(fixture.app.handle(&foreign).status, 403);
    assert_eq!(fixture.control.factory_calls.load(Ordering::Relaxed), 0);
    let providers =
        fixture.app.handle(&request("GET", "/app/v1/ai/providers", Some(&fixture.cookie), Json::Null));
    assert_eq!(providers.status, 200);
    assert!(providers.body.windows(b"ready".len()).any(|bytes| bytes == b"ready"));
}

#[test]
fn ai_http_status_and_cancellation_hide_other_account_and_editor_jobs() {
    let fixture = Fixture::new(false);
    let started = fixture.start();
    let id = field(&started, "id");
    for (cookie, editor) in [(&fixture.other_cookie, fixture.editor.as_str()), (&fixture.cookie, "editor-b")]
    {
        assert_eq!(fixture.status(id, cookie, editor, REVISION).status, 404);
        let cancelled = fixture.app.handle(&request(
            "POST",
            &format!("/app/v1/ai/designs/{id}/cancel"),
            Some(cookie),
            object(vec![("editor", text(editor))]),
        ));
        assert_eq!(cancelled.status, 404);
    }
    let stolen_connection = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.other_cookie),
        start(&fixture.account, &fixture.other_editor),
    ));
    assert_eq!(stolen_connection.status, 403);
    let completed = fixture.completed(id);
    assert_eq!(field(&completed, "phase"), "completed");
    let stale = fixture.status(id, &fixture.cookie, &fixture.editor, "live-editor-18");
    assert_eq!(stale.status, 200);
    assert_eq!(field(&value(&stale), "phase"), "stale");
    assert_eq!(value(&stale).get("proposal"), Some(&Json::Null));
}

#[test]
fn ai_http_completion_returns_typed_command_inputs_and_preserves_designer_source() {
    let fixture = Fixture::new(false);
    let started = fixture.start();
    let status = fixture.completed(field(&started, "id"));
    let proposal = status.get("proposal").unwrap();
    assert_eq!(field(proposal, "revision"), REVISION);
    let Json::Array(commands) = proposal.get("commands").unwrap() else { panic!("no command inputs") };
    for (target, expected) in [
        ("pages/home.dsn#home@layout.flow", "vertical"),
        ("pages/home.dsn#home/label@interaction.pointer.click", "increment $count"),
    ] {
        let command = commands.iter().find(|command| command.get("target") == Some(&text(target))).unwrap();
        assert_eq!(field(command, "op"), "set");
        assert_eq!(field(command, "value-kind"), "value");
        assert_eq!(field(command, "value-source"), expected);
        assert!(!field(command, "value-key").is_empty());
    }
    let preview = proposal.get("preview").unwrap().get("files").unwrap();
    let page = field(preview, "pages/home.dsn");
    assert!(page.contains("// Keep the human note."));
    assert!(page.contains("\"After\""));
    assert!(page.contains("increment $count"));
    assert_eq!(field(preview, ".private/note"), "never-send-to-provider");
    let image = preview.get("assets/images/mark.png").unwrap();
    assert_eq!(base64::decode(field(image, "base64")).unwrap(), [0, 255, 0, 128]);
    assert_eq!(field(image, "mime"), "image/png");
    for sent in
        fixture.control.snapshots.lock().unwrap().iter().chain(fixture.control.results.lock().unwrap().iter())
    {
        assert!(!sent.to_text().contains("never-send-to-provider"));
        assert!(!sent.to_text().contains(".private/note"));
    }
    let projects = fixture.app.handle(&request("GET", "/app/v1/projects", Some(&fixture.cookie), Json::Null));
    assert_eq!(projects.status, 200);
    assert_eq!(value(&projects), Json::Array(Vec::new()));

    // Terminal jobs retain their slot until the authenticated owner releases
    // them. Release must make that exact ID disappear and permit another job.
    let second = fixture.start();
    fixture.completed(field(&second, "id"));
    let full = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        start(&fixture.account, &fixture.editor),
    ));
    assert_eq!(full.status, 413);
    let released = fixture.app.handle(&request(
        "POST",
        &format!("/app/v1/ai/designs/{}/release", field(&started, "id")),
        Some(&fixture.cookie),
        object(vec![("editor", text(&fixture.editor))]),
    ));
    assert_eq!(released.status, 204);
    assert_eq!(fixture.status(field(&started, "id"), &fixture.cookie, &fixture.editor, REVISION).status, 404);
    let next = fixture.start();
    fixture.completed(field(&next, "id"));
}

#[test]
fn ai_http_cancellation_and_project_routes_work_while_provider_io_is_blocked() {
    let fixture = Fixture::new(true);
    let started = fixture.start();
    let id = field(&started, "id").to_string();
    fixture.control.wait_until(|| *fixture.control.entered.lock().unwrap());
    let app = fixture.app.clone();
    let cookie = fixture.cookie.clone();
    let worker_id = id.clone();
    let editor = fixture.editor.clone();
    let (sent, received) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let cancelled = app.handle(&request(
            "POST",
            &format!("/app/v1/ai/designs/{worker_id}/cancel"),
            Some(&cookie),
            object(vec![("editor", text(&editor))]),
        ));
        let listed = app.handle(&request("GET", "/app/v1/projects", Some(&cookie), Json::Null));
        let created = app.handle(&request(
            "POST",
            "/app/v1/projects",
            Some(&cookie),
            object(vec![("name", text("Saved while AI waits")), ("files", files())]),
        ));
        sent.send((cancelled, listed.status, created.status)).unwrap();
    });
    let during_wait = received.recv_timeout(Duration::from_secs(5));
    fixture.control.release();
    let (cancelled, listed, created) = during_wait.expect("AI I/O blocked account/project routes");
    reader.join().unwrap();
    assert_eq!(cancelled.status, 200);
    assert_eq!(field(&value(&cancelled), "phase"), "cancelled");
    assert_eq!(listed, 200);
    assert_eq!(created, 201);
    fixture.control.wait_until(|| fixture.control.cancelled.load(Ordering::Acquire) > 0);
    let late = fixture.status(&id, &fixture.cookie, &fixture.editor, REVISION);
    assert_eq!(late.status, 200);
    assert_eq!(field(&value(&late), "phase"), "cancelled");
    assert_eq!(value(&late).get("proposal"), Some(&Json::Null));
}

#[test]
fn ai_http_logout_cancels_only_the_current_authenticated_session() {
    let fixture = Fixture::new(true);
    fixture.control.observe_cancellation.store(true, Ordering::Release);
    let current_job = fixture.start();
    let current_id = field(&current_job, "id");
    let other_device = login(&fixture.app, "ada@example.test");
    let other_editor = open_editor(&fixture.app, &other_device);
    let other_job = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&other_device),
        start(&fixture.account, &other_editor),
    ));
    assert_eq!(other_job.status, 201);
    let other_job = value(&other_job);
    let other_id = field(&other_job, "id");
    fixture.control.wait_until(|| fixture.control.entered_count.load(Ordering::Acquire) == 2);

    // Same account and editor labels still do not authorize another device's
    // generation context; the real authenticated session owns each job.
    assert_eq!(fixture.status(current_id, &other_device, &fixture.editor, REVISION).status, 404);
    assert_eq!(fixture.status(other_id, &fixture.cookie, &fixture.editor, REVISION).status, 404);
    // Admit a third HTTP request through authentication, then pause its provider
    // authorization. Logout must invalidate this in-flight start before insert.
    fixture.control.block_next_authorization.store(true, Ordering::Release);
    let app = fixture.app.clone();
    let cookie = fixture.cookie.clone();
    let input = start(&fixture.account, &fixture.editor);
    let (sent, received) = mpsc::channel();
    let racing_start = std::thread::spawn(move || {
        let reply = app.handle(&request("POST", "/app/v1/ai/designs", Some(&cookie), input));
        sent.send(reply.status).unwrap();
    });
    fixture.control.wait_until(|| fixture.control.authorization_entered.load(Ordering::Acquire));
    let logout = fixture.app.handle(&request("POST", "/app/v1/logout", Some(&fixture.cookie), Json::Null));
    assert_eq!(logout.status, 204);
    fixture.control.release_authorization();
    assert_eq!(received.recv_timeout(Duration::from_secs(5)).unwrap(), 401);
    racing_start.join().unwrap();
    fixture.control.wait_until(|| fixture.control.observed_cancellation.load(Ordering::Acquire) == 1);
    fixture.control.wait_until(|| fixture.control.cancelled.load(Ordering::Acquire) == 1);
    assert_eq!(fixture.status(current_id, &fixture.cookie, &fixture.editor, REVISION).status, 401);
    let other_status = fixture.status(other_id, &other_device, &other_editor, REVISION);
    assert_eq!(other_status.status, 200);
    assert_eq!(field(&value(&other_status), "phase"), "running");
    let providers =
        fixture.app.handle(&request("GET", "/app/v1/ai/providers", Some(&other_device), Json::Null));
    assert_eq!(providers.status, 200);

    fixture.control.release();
    let completed = fixture.completed_as(other_id, &other_device, &other_editor);
    assert_eq!(field(&completed, "phase"), "completed");
    assert_eq!(fixture.control.observed_cancellation.load(Ordering::Acquire), 1);
    assert_eq!(fixture.control.cancelled.load(Ordering::Acquire), 1);
}

fn client() -> (Value, Adapter) {
    let folder = read_folder(
        [
            ("package.dsn", include_str!("fixtures/ai-client/package.dsn")),
            ("contract.dsn", include_str!("fixtures/ai-client/contract.dsn")),
            ("pages/client.dsn", include_str!("fixtures/ai-client/pages/client.dsn")),
        ]
        .into_iter()
        .map(|(name, source)| (name.into(), Content::Text(Rc::from(source))))
        .collect(),
        &[],
    );
    assert!(folder.diagnostics.is_empty(), "{:#?}", folder.diagnostics);
    let diagnostics = desen_core::check::check_package(&folder.package);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    let bindings = include_bytes!("fixtures/ai-client.bindings.json");
    let diagnostics = desen_core::binding::deploy_check(bindings, &folder.package);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let adapter = Adapter::new(&folder.package, Some(bindings));
    (package_value(&folder), adapter)
}

fn record(value: &Value, key: &str) -> Value {
    let Value::Record(record) = value else { panic!("record field {key}") };
    record.get(key).unwrap_or_else(|| panic!("missing record field {key}")).clone()
}

fn client_result(client: &Value, document: &Value, proposal: &Value, revision: &str) -> Value {
    let arguments = Value::record(
        [
            (Rc::from("document"), document.clone()),
            (Rc::from("proposal"), proposal.clone()),
            (Rc::from("revision"), Value::text(revision)),
        ]
        .into_iter()
        .collect(),
    );
    let scope = Value::record(
        [
            (Rc::from("environment"), Value::record(Default::default())),
            (Rc::from("modes"), Value::record(Default::default())),
            (Rc::from("arguments"), arguments),
            (Rc::from("states"), Value::record(Default::default())),
            (Rc::from("data"), Value::record(Default::default())),
            (Rc::from("statuses"), Value::record(Default::default())),
            (Rc::from("forced"), Value::record(Default::default())),
            (Rc::from("now"), Value::Time(0.0)),
            (Rc::from("seed"), Value::Number(7.0)),
        ]
        .into_iter()
        .collect(),
    );
    let (nodes, _) = desen_core::runtime::expand(client, "pages/client.dsn#client", &scope).unwrap();
    let Value::List(nodes) = nodes else { panic!("expanded client roots") };
    assert_eq!(record(&nodes[0], "diagnostics"), Value::list(Vec::new()));
    record(&record(&nodes[0], "properties"), "identity.metadata")
}

#[test]
fn ai_binding_response_drives_ordinary_designed_command_parsing_and_atomic_apply() {
    let fixture = Fixture::new(false);
    let started = fixture.start();
    let id = field(&started, "id");
    fixture.completed(id);
    let (client, adapter) = client();
    let bound = adapter
        .request(
            "ai-status",
            &[
                (Rc::from("job"), Value::text(id)),
                (Rc::from("editor"), Value::text(&fixture.editor)),
                (Rc::from("revision"), Value::text(REVISION)),
            ],
        )
        .unwrap();
    assert_eq!(bound.method, Method::Post);
    assert!(bound.cookies);
    assert!(bound.credentials.is_empty());
    let target = bound.url.strip_prefix(ORIGIN).unwrap();
    let reply = fixture.app.handle(&request(
        "POST",
        target,
        Some(&fixture.cookie),
        json::parse_bytes(bound.body.as_deref().unwrap()).unwrap(),
    ));
    assert_eq!(reply.status, 200);
    let status = adapter.respond("ai-status", reply.status, &reply.body).unwrap();
    assert_eq!(record(&status, "phase"), Value::symbol("completed"));
    assert_eq!(record(&status, "editor"), Value::text(&fixture.editor));
    let proposal = record(&status, "proposal");
    let folder = read_folder(
        vec![
            ("package.dsn".into(), Content::Text(Rc::from(MANIFEST))),
            ("pages/home.dsn".into(), Content::Text(Rc::from(PAGE))),
            (".private/note".into(), Content::Text(Rc::from("never-send-to-provider"))),
            (
                "assets/images/mark.png".into(),
                Content::from_bytes("assets/images/mark.png", vec![0, 255, 0, 128]),
            ),
        ],
        &[],
    );
    assert!(folder.diagnostics.is_empty(), "{:#?}", folder.diagnostics);
    let document = package_value(&folder);
    let result = client_result(&client, &document, &proposal, REVISION);
    assert_eq!(record(&result, "diagnostics"), Value::list(Vec::new()));
    let applied = record(&result, "result");
    assert_eq!(record(&applied, "refusal"), Value::None);
    assert_eq!(record(&applied, "selection"), record(&proposal, "selection"));
    assert_eq!(record(&applied, "page"), record(&proposal, "page"));
    let Value::Record(files) = record(&applied, "files") else { panic!("canonical result files") };
    let after_folder = read_folder(
        files
            .iter()
            .map(|(path, value)| {
                let content = match value {
                    Value::Text(text) => Content::Text(text.clone()),
                    Value::File(file) => Content::File(file.clone()),
                    _ => panic!("canonical file content at {path}"),
                };
                (path.to_string(), content)
            })
            .collect(),
        &[],
    );
    assert!(after_folder.diagnostics.is_empty(), "{:#?}", after_folder.diagnostics);
    let after = package_value(&after_folder);
    assert!(!after.same(&document));
    let written = written_value(&after).unwrap();
    let original = written_value(&document).unwrap();
    assert_eq!(
        written.files.iter().find(|(path, _)| path == "assets/images/mark.png").unwrap(),
        original.files.iter().find(|(path, _)| path == "assets/images/mark.png").unwrap()
    );
    let sources = desen_core::syntax::format_package(&written.package);
    let page = &sources.iter().find(|(path, _)| path == "pages/home.dsn").unwrap().1;
    assert!(page.contains("increment $count"), "{page}");
    assert!(page.contains("// Keep the human note."), "{page}");
    assert!(page.contains("content.text.value: \"After\""), "{page}");
    let stale = client_result(&client, &document, &proposal, "human-edited-revision");
    assert_eq!(record(&stale, "stale"), Value::Boolean(true));
    assert_eq!(record(&stale, "result"), Value::None);

    // A binding can carry source that the property parser rejects. The
    // designed decoder must keep the entire transaction unapplied.
    let Value::Record(mut malformed) = proposal.clone() else { panic!("proposal record") };
    let Value::List(commands) = record(&proposal, "commands") else { panic!("commands list") };
    let mut commands = commands.to_vec();
    let Value::Record(command) = commands.last_mut().unwrap() else { panic!("last command") };
    Rc::make_mut(command).insert(Rc::from("value-source"), Value::text("[broken"));
    Rc::make_mut(&mut malformed).insert(Rc::from("commands"), Value::list(commands));
    let rejected = client_result(&client, &document, &Value::Record(malformed), REVISION);
    assert_eq!(record(&rejected, "result"), Value::None);
    let Value::List(errors) = record(&rejected, "diagnostics") else { panic!("parse diagnostics") };
    assert!(!errors.is_empty());
}

#[test]
fn ai_http_flat_package_files_preserve_source_bytes_and_asset_mime() {
    let fixture = Fixture::new(false);
    let flat = object(vec![
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(PAGE)),
        (
            "assets/images/mark.png",
            object(vec![("name", text("mark.png")), ("type", text("image/png")), ("data", text("AP8AgA=="))]),
        ),
    ]);
    let Json::Object(mut input) = start(&fixture.account, &fixture.editor) else { panic!("start fields") };
    input.iter_mut().find(|(name, _)| name == "files").unwrap().1 = flat;
    let started = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        Json::Object(input),
    ));
    assert_eq!(started.status, 201, "{}", String::from_utf8_lossy(&started.body));
    let started = value(&started);
    let completed = fixture.completed(field(&started, "id"));
    let preview = completed.get("proposal").unwrap().get("preview").unwrap().get("files").unwrap();
    let snapshots = fixture.control.snapshots.lock().unwrap();
    let model = snapshots.first().unwrap().get("files").unwrap();
    assert_eq!(field(model, "package.dsn"), MANIFEST);
    assert_eq!(field(model, "pages/home.dsn"), PAGE);
    assert_eq!(field(preview, "package.dsn"), MANIFEST);
    let page = field(preview, "pages/home.dsn");
    assert!(page.contains("// Keep the human note."));
    assert!(page.contains("content.text.value: \"After\""));
    for files in [model, preview] {
        let image = files.get("assets/images/mark.png").unwrap();
        assert_eq!(field(image, "mime"), "image/png");
        assert_eq!(base64::decode(field(image, "base64")).unwrap(), [0, 255, 0, 128]);
    }
}

fn editor_action(fixture: &Fixture, cookie: &str, id: &str, action: &str) -> Reply {
    fixture.app.handle(&request(
        "POST",
        &format!("/app/v1/ai/editors/{id}/{action}"),
        Some(cookie),
        object(Vec::new()),
    ))
}

#[test]
fn ai_http_editors_are_server_minted_and_closing_is_idempotent_without_existence_leaks() {
    let fixture = Fixture::new(false);
    let unknown = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        start(&fixture.account, "unregistered-editor"),
    ));
    assert_eq!(unknown.status, 404);
    assert_eq!(fixture.control.factory_calls.load(Ordering::Acquire), 0);
    let other_device = login(&fixture.app, "ada@example.test");
    for cookie in [&fixture.other_cookie, &other_device] {
        assert_eq!(editor_action(&fixture, cookie, &fixture.editor, "close").status, 204);
        assert_eq!(editor_action(&fixture, cookie, &fixture.editor, "renew").status, 404);
    }
    let renewed = editor_action(&fixture, &fixture.cookie, &fixture.editor, "renew");
    assert_eq!(renewed.status, 200);
    assert_eq!(field(&value(&renewed), "id"), fixture.editor);
    for id in [fixture.editor.as_str(), fixture.editor.as_str(), "unknown"] {
        assert_eq!(editor_action(&fixture, &fixture.cookie, id, "close").status, 204);
    }
    assert_eq!(editor_action(&fixture, &fixture.cookie, &fixture.editor, "renew").status, 404);
    let stale = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        start(&fixture.account, &fixture.editor),
    ));
    assert_eq!(stale.status, 404);
    assert_eq!(fixture.control.factory_calls.load(Ordering::Acquire), 0);
    let next = open_editor(&fixture.app, &fixture.cookie);
    assert_ne!(next, fixture.editor);
    let started = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        start(&fixture.account, &next),
    ));
    assert_eq!(started.status, 201);
    assert_eq!(field(&value(&started), "editor"), next);
    let completed = fixture.completed_as(field(&value(&started), "id"), &fixture.cookie, &next);
    assert_eq!(field(&completed, "editor"), next);
}

#[test]
fn ai_http_close_covers_a_start_whose_authorization_has_not_returned_a_job_id() {
    let fixture = Fixture::new(false);
    fixture.control.block_next_authorization.store(true, Ordering::Release);
    let app = fixture.app.clone();
    let cookie = fixture.cookie.clone();
    let input = start(&fixture.account, &fixture.editor);
    let worker =
        std::thread::spawn(move || app.handle(&request("POST", "/app/v1/ai/designs", Some(&cookie), input)));
    fixture.control.wait_until(|| fixture.control.authorization_entered.load(Ordering::Acquire));
    assert_eq!(editor_action(&fixture, &fixture.cookie, &fixture.editor, "close").status, 204);
    fixture.control.release_authorization();
    assert_eq!(worker.join().unwrap().status, 404);
    assert!(fixture.control.snapshots.lock().unwrap().is_empty());
    let next = open_editor(&fixture.app, &fixture.cookie);
    let started = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        start(&fixture.account, &next),
    ));
    assert_eq!(started.status, 201);
    fixture.completed_as(field(&value(&started), "id"), &fixture.cookie, &next);
}

#[test]
fn ai_http_adapter_construction_owns_an_admission_slot_and_close_reclaims_it_after_return() {
    let fixture = Fixture::new(false);
    fixture.control.block_next_factory.store(true, Ordering::Release);
    let app = fixture.app.clone();
    let cookie = fixture.cookie.clone();
    let input = start(&fixture.account, &fixture.editor);
    let worker =
        std::thread::spawn(move || app.handle(&request("POST", "/app/v1/ai/designs", Some(&cookie), input)));
    fixture.control.wait_until(|| fixture.control.factory_entered.load(Ordering::Acquire));
    let second = fixture.start();
    fixture.completed(field(&second, "id"));
    let calls = fixture.control.factory_calls.load(Ordering::Acquire);
    let full = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        start(&fixture.account, &fixture.editor),
    ));
    assert_eq!(full.status, 413);
    assert_eq!(
        fixture.control.factory_calls.load(Ordering::Acquire),
        calls,
        "full admission cannot enter the factory"
    );
    assert_eq!(editor_action(&fixture, &fixture.cookie, &fixture.editor, "close").status, 204);
    fixture.control.release_authorization();
    assert_eq!(worker.join().unwrap().status, 404);
    let next = open_editor(&fixture.app, &fixture.cookie);
    let started = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        start(&fixture.account, &next),
    ));
    assert_eq!(started.status, 201);
    fixture.completed_as(field(&value(&started), "id"), &fixture.cookie, &next);
}

#[test]
fn ai_http_context_close_finishes_cleanup_after_cancel_release_and_unmount_race() {
    let fixture = Fixture::new(true);
    let started = fixture.start();
    let id = field(&started, "id");
    fixture.control.wait_until(|| fixture.control.entered_count.load(Ordering::Acquire) == 1);
    let cancelled = fixture.app.handle(&request(
        "POST",
        &format!("/app/v1/ai/designs/{id}/cancel"),
        Some(&fixture.cookie),
        object(vec![("editor", text(&fixture.editor))]),
    ));
    assert_eq!(cancelled.status, 200);
    let premature = fixture.app.handle(&request(
        "POST",
        &format!("/app/v1/ai/designs/{id}/release"),
        Some(&fixture.cookie),
        object(vec![("editor", text(&fixture.editor))]),
    ));
    assert_eq!(premature.status, 409);
    // Closing is valid even when the transport is still running and the screen
    // will no longer poll or retry a job-specific release.
    assert_eq!(editor_action(&fixture, &fixture.cookie, &fixture.editor, "close").status, 204);
    fixture.control.observe_cancellation.store(true, Ordering::Release);
    fixture.control.wake.notify_all();
    fixture.control.wait_until(|| fixture.control.cancelled.load(Ordering::Acquire) == 1);
    assert_eq!(fixture.status(id, &fixture.cookie, &fixture.editor, REVISION).status, 404);
    let next = open_editor(&fixture.app, &fixture.cookie);
    fixture.control.release();
    let restarted = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        start(&fixture.account, &next),
    ));
    assert_eq!(restarted.status, 201);
    fixture.completed_as(field(&value(&restarted), "id"), &fixture.cookie, &next);
}

#[test]
fn ai_editor_lease_actions_use_real_empty_body_contract_bindings() {
    let fixture = Fixture::new(false);
    let (_, adapter) = client();
    let opened = adapter.request("ai-editor-open", &[]).unwrap();
    assert!(opened.body.is_none());
    let reply = fixture.app.handle(&request(
        "POST",
        opened.url.strip_prefix(ORIGIN).unwrap(),
        Some(&fixture.cookie),
        Json::Null,
    ));
    assert_eq!(reply.status, 201);
    let lease = adapter.respond("ai-editor-open", reply.status, &reply.body).unwrap();
    let id = record(&lease, "id");
    let arguments = [(Rc::from("editor"), id.clone())];
    for (action, expected) in [("ai-editor-renew", 200), ("ai-editor-close", 204)] {
        let bound = adapter.request(action, &arguments).unwrap();
        assert!(bound.body.is_none());
        let reply = fixture.app.handle(&request(
            "POST",
            bound.url.strip_prefix(ORIGIN).unwrap(),
            Some(&fixture.cookie),
            Json::Null,
        ));
        assert_eq!(reply.status, expected);
        let result = adapter.respond(action, reply.status, &reply.body).unwrap();
        if action == "ai-editor-renew" {
            assert_eq!(record(&result, "id"), id);
        } else {
            assert_eq!(result, Value::None);
        }
    }
}

#[test]
fn ai_connections_use_authenticated_account_catalogs_and_the_real_typed_binding() {
    let fixture = Fixture::new(false);
    let anonymous = fixture.app.handle(&request("GET", "/app/v1/ai/connections", None, Json::Null));
    assert_eq!(anonymous.status, 401);
    let mut foreign = request("GET", "/app/v1/ai/connections", Some(&fixture.cookie), Json::Null);
    foreign.headers.insert("origin".into(), "https://foreign.example.test".into());
    assert_eq!(fixture.app.handle(&foreign).status, 403);
    assert_eq!(fixture.control.factory_calls.load(Ordering::Acquire), 0);
    let (_, adapter) = client();
    let bound = adapter.request("ai-connections", &[]).unwrap();
    assert_eq!(bound.method, Method::Get);
    assert!(bound.cookies);
    assert!(bound.credentials.is_empty());
    let reply = fixture.app.handle(&request(
        "GET",
        bound.url.strip_prefix(ORIGIN).unwrap(),
        Some(&fixture.cookie),
        Json::Null,
    ));
    assert_eq!(reply.status, 200);
    let catalog = adapter.respond("ai-connections", reply.status, &reply.body).unwrap();
    let Value::List(connections) = catalog else { panic!("typed connections list") };
    assert_eq!(connections.len(), 1);
    assert_eq!(record(&connections[0], "id"), Value::text(&connection_for(&fixture.account)));
    assert_eq!(record(&connections[0], "provider"), Value::symbol("chatgpt"));
    assert_eq!(record(&connections[0], "label"), Value::text("Fixture subscription"));
    let Value::List(models) = record(&connections[0], "models") else { panic!("typed model list") };
    assert_eq!(record(&models[0], "id"), Value::text("test-model"));
    assert_eq!(record(&models[0], "label"), Value::text("Fixture model"));
    let other = fixture.app.handle(&request(
        "GET",
        "/app/v1/ai/connections",
        Some(&fixture.other_cookie),
        Json::Null,
    ));
    assert_eq!(other.status, 200);
    assert!(!value(&other).to_text().contains(&connection_for(&fixture.account)));
    assert_ne!(value(&other), value(&reply));
}

#[test]
fn ai_connections_unconfigured_and_malformed_host_catalogs_are_explicit_failures() {
    let unconfigured = Fixture::configured(false, true, 2 << 20);
    let reply = unconfigured.app.handle(&request(
        "GET",
        "/app/v1/ai/connections",
        Some(&unconfigured.cookie),
        Json::Null,
    ));
    assert_eq!(reply.status, 503);
    assert_eq!(field(&value(&reply), "kind"), "unconfigured");
    let fixture = Fixture::new(false);
    let connection = Connection {
        revoked: None,
        id: connection_for(&fixture.account),
        label: "do-not-echo-host-response".into(),
        provider: Provider::ChatGpt,
        models: Vec::new(),
    };
    *fixture.control.catalog.lock().unwrap() = Some(vec![connection.clone(), connection]);
    let reply =
        fixture.app.handle(&request("GET", "/app/v1/ai/connections", Some(&fixture.cookie), Json::Null));
    assert_eq!(reply.status, 503);
    assert_eq!(field(&value(&reply), "kind"), "unavailable");
    assert!(!String::from_utf8_lossy(&reply.body).contains("do-not-echo-host-response"));
    *fixture.control.catalog.lock().unwrap() = Some(Vec::new());
    let empty =
        fixture.app.handle(&request("GET", "/app/v1/ai/connections", Some(&fixture.cookie), Json::Null));
    assert_eq!(empty.status, 200);
    assert_eq!(value(&empty), Json::Array(Vec::new()));
}

#[test]
fn ai_catalog_encoded_budget_and_generation_authorization_are_independent() {
    let fixture = Fixture::configured(false, false, 512);
    *fixture.control.catalog.lock().unwrap() = Some(vec![Connection {
        revoked: None,
        id: "connection".into(),
        label: "\"".repeat(512),
        provider: Provider::Claude,
        models: Vec::new(),
    }]);
    let reply =
        fixture.app.handle(&request("GET", "/app/v1/ai/connections", Some(&fixture.cookie), Json::Null));
    assert_eq!(reply.status, 413);
    assert_eq!(field(&value(&reply), "kind"), "resource-limit");
    let fixture = Fixture::new(false);
    *fixture.control.catalog.lock().unwrap() = Some(vec![Connection {
        revoked: None,
        id: connection_for(&fixture.account),
        label: "Fixture subscription".into(),
        provider: Provider::ChatGpt,
        models: vec![Model { id: "no-longer-authorized".into(), label: "Former model".into() }],
    }]);
    let catalog =
        fixture.app.handle(&request("GET", "/app/v1/ai/connections", Some(&fixture.cookie), Json::Null));
    assert_eq!(catalog.status, 200);
    let Json::Object(mut input) = start(&fixture.account, &fixture.editor) else { panic!("start fields") };
    input.iter_mut().find(|(name, _)| name == "model").unwrap().1 = text("no-longer-authorized");
    let reply = fixture.app.handle(&request(
        "POST",
        "/app/v1/ai/designs",
        Some(&fixture.cookie),
        Json::Object(input),
    ));
    assert_eq!(reply.status, 403, "discovery cannot grant generation permission");
    assert!(fixture.control.snapshots.lock().unwrap().is_empty());
}

fn measured_overview(app: &App, cookie: &str) -> Json {
    let reply = app.handle(&request("GET", "/app/v1/ai/usage", Some(cookie), Json::Null));
    assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
    value(&reply)
}

fn measured_provider(overview: &Json) -> &Json {
    let Some(Json::Array(providers)) = overview.get("providers") else { panic!("provider usage list") };
    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].get("provider"), Some(&text("chatgpt")));
    &providers[0]
}

fn measured_jobs(app: &App, cookie: &str, expected: usize) -> Json {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let overview = measured_overview(app, cookie);
        if matches!(overview.get("providers"), Some(Json::Array(providers)) if !providers.is_empty())
            && measured_provider(&overview).get("jobs") == Some(&Json::Number(expected as f64))
        {
            return overview;
        }
        assert!(Instant::now() < deadline, "usage must be collected by worker completion");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn release_measured_job(fixture: &Fixture, id: &str) {
    let reply = fixture.app.handle(&request(
        "POST",
        &format!("/app/v1/ai/designs/{id}/release"),
        Some(&fixture.cookie),
        object(vec![("editor", text(&fixture.editor))]),
    ));
    assert_eq!(reply.status, 204);
}

fn quota_account() -> desen_app_server::ai::quota::Account {
    use desen_app_server::ai::quota::{Account, Window};
    let mut account = Account::new(Provider::Claude, "Fixture account");
    account.connection = Some("claude-fixture".into());
    account.source = Some("claude-code-get-usage");
    account.observed_at_ms = Some(1_792_720_000_000);
    account.windows = vec![
        Window {
            id: "five_hour".into(),
            window: "five-hour",
            label: None,
            duration_minutes: Some(300),
            utilization: Some(0.25),
            resets_at_ms: Some(1_792_730_000_000),
        },
        Window {
            id: "seven_day".into(),
            window: "seven-day",
            label: None,
            duration_minutes: Some(10_080),
            utilization: None,
            resets_at_ms: None,
        },
    ];
    account
}

fn account_quotas(overview: &Json) -> &[Json] {
    let Some(Json::Array(quotas)) = overview.get("quotas") else { panic!("account quota list") };
    quotas
}

#[test]
fn account_quota_refresh_is_authenticated_account_private_and_separate_from_job_tokens() {
    let fixture = Fixture::new(false);
    *fixture.control.quotas.lock().unwrap() = vec![quota_account()];
    assert_eq!(fixture.app.handle(&request("GET", "/app/v1/ai/usage", None, Json::Null)).status, 401);
    let mut foreign = request("GET", "/app/v1/ai/usage", Some(&fixture.cookie), Json::Null);
    foreign.headers.insert("origin".into(), "https://foreign.example.test".into());
    assert_eq!(fixture.app.handle(&foreign).status, 403);
    assert_eq!(fixture.control.quota_calls.load(Ordering::Relaxed), 0);

    let overview = measured_overview(&fixture.app, &fixture.cookie);
    let quotas = account_quotas(&overview);
    assert_eq!(quotas.len(), 1);
    assert_eq!(quotas[0].get("connection"), Some(&text("claude-fixture")));
    assert_eq!(quotas[0].get("source"), Some(&text("claude-code-get-usage")));
    assert_eq!(quotas[0].get("status"), Some(&text("available")));
    let Some(Json::Array(windows)) = quotas[0].get("windows") else { panic!("actual windows") };
    assert_eq!(windows[0].get("utilization"), Some(&Json::Number(0.25)));
    assert_eq!(windows[0].get("resets-at-ms"), Some(&Json::Number(1_792_730_000_000.0)));
    assert_eq!(windows[0].get("status"), Some(&text("available")));
    assert_eq!(windows[1].get("utilization"), Some(&Json::Null));
    assert_eq!(windows[1].get("status"), Some(&text("unavailable")));
    assert_eq!(overview.get("providers"), Some(&Json::Array(vec![])));
    assert!(account_quotas(&measured_overview(&fixture.app, &fixture.other_cookie)).is_empty());
    fixture.control.quotas.lock().unwrap()[0].windows[0].utilization = Some(0.375);
    let refreshed = measured_overview(&fixture.app, &fixture.cookie);
    let Some(Json::Array(windows)) = account_quotas(&refreshed)[0].get("windows") else { panic!("windows") };
    assert_eq!(windows[0].get("utilization"), Some(&Json::Number(0.375)));
    assert_eq!(fixture.control.quota_calls.load(Ordering::Relaxed), 3);
    assert!(fixture.control.snapshots.lock().unwrap().is_empty(), "quota refresh never generates");
}

#[test]
fn account_quota_failures_stale_windows_and_invalid_numbers_never_become_fresh_zeroes() {
    let fixture = Fixture::new(false);
    let queued = fixture.start();
    fixture.completed(field(&queued, "id"));
    let before = measured_jobs(&fixture.app, &fixture.cookie, 1);
    *fixture.control.quota_failure.lock().unwrap() = Some(Failure::new(FailureKind::Network));
    let failed = measured_overview(&fixture.app, &fixture.cookie);
    assert_eq!(failed.get("providers"), before.get("providers"));
    let quotas = account_quotas(&failed);
    assert_eq!(quotas.len(), 2, "both configured provider scopes stay explicit after query failure");
    for quota in quotas {
        assert_eq!(quota.get("status"), Some(&text("unavailable")));
        assert_eq!(quota.get("observed-at-ms"), Some(&Json::Null));
        assert_eq!(quota.get("windows"), Some(&Json::Array(vec![])));
    }
    *fixture.control.quota_failure.lock().unwrap() = None;
    let mut account = quota_account();
    account.windows[0].resets_at_ms = account.observed_at_ms;
    account.windows[1].utilization = Some(0.0);
    *fixture.control.quotas.lock().unwrap() = vec![account.clone()];
    let overview = measured_overview(&fixture.app, &fixture.cookie);
    let Some(Json::Array(windows)) = account_quotas(&overview)[0].get("windows") else { panic!("windows") };
    assert_eq!(windows[0].get("status"), Some(&text("stale")));
    assert_eq!(windows[0].get("utilization"), Some(&Json::Number(0.25)));
    assert_eq!(windows[1].get("status"), Some(&text("available")));
    assert_eq!(windows[1].get("utilization"), Some(&Json::Number(0.0)));
    for invalid in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
        account.windows[0].utilization = Some(invalid);
        *fixture.control.quotas.lock().unwrap() = vec![account.clone()];
        let overview = measured_overview(&fixture.app, &fixture.cookie);
        assert_eq!(overview.get("providers"), before.get("providers"));
        assert_eq!(account_quotas(&overview)[0].get("status"), Some(&text("unavailable")));
        assert_eq!(account_quotas(&overview)[0].get("windows"), Some(&Json::Array(vec![])));
    }
}

#[test]
fn account_quota_result_is_rejected_when_its_authenticated_session_ends_during_refresh() {
    let fixture = Fixture::new(false);
    *fixture.control.quotas.lock().unwrap() = vec![quota_account()];
    fixture.control.block_next_quota.store(true, Ordering::Release);
    let app = fixture.app.clone();
    let cookie = fixture.cookie.clone();
    let worker = std::thread::spawn(move || {
        app.handle(&request("GET", "/app/v1/ai/usage", Some(&cookie), Json::Null))
    });
    fixture.control.wait_until(|| fixture.control.quota_entered.load(Ordering::Acquire));
    assert_eq!(
        fixture.app.handle(&request("POST", "/app/v1/logout", Some(&fixture.cookie), Json::Null)).status,
        204
    );
    fixture.control.release_authorization();
    let reply = worker.join().unwrap();
    assert_eq!(reply.status, 401);
    assert!(!String::from_utf8_lossy(&reply.body).contains("Fixture account"));
    assert!(account_quotas(&measured_overview(&fixture.app, &fixture.other_cookie)).is_empty());
}

#[test]
fn measured_usage_overview_is_account_private_without_invented_initial_tokens() {
    let fixture = Fixture::new(false);
    let unauthorized = fixture.app.handle(&request("GET", "/app/v1/ai/usage", None, Json::Null));
    assert_eq!(unauthorized.status, 401);
    let mut foreign = request("GET", "/app/v1/ai/usage", Some(&fixture.cookie), Json::Null);
    foreign.headers.insert("origin".into(), "https://foreign.example.test".into());
    assert_eq!(fixture.app.handle(&foreign).status, 403);
    let before = fixture.control.factory_calls.load(Ordering::Relaxed);
    for cookie in [&fixture.cookie, &fixture.other_cookie] {
        let overview = measured_overview(&fixture.app, cookie);
        assert_eq!(overview.get("since-ms"), Some(&Json::Null));
        assert_eq!(overview.get("updated-ms"), Some(&Json::Null));
        assert_eq!(overview.get("providers"), Some(&Json::Array(vec![])));
    }
    assert_eq!(
        fixture.control.factory_calls.load(Ordering::Relaxed),
        before,
        "local collection does not call providers"
    );
}

#[test]
fn measured_usage_collection_survives_release_and_backend_restart_without_backfill() {
    let fixture = Fixture::new(false);
    let queued = fixture.start();
    fixture.completed(field(&queued, "id"));
    let overview = measured_jobs(&fixture.app, &fixture.cookie, 1);
    let provider = measured_provider(&overview);
    assert_eq!(provider.get("reported-jobs"), Some(&Json::Number(0.0)));
    assert_eq!(provider.get("partial-jobs"), Some(&Json::Number(1.0)));
    assert_eq!(provider.get("availability"), Some(&text("unavailable")));
    for key in [
        "input-tokens",
        "uncached-input-tokens",
        "output-tokens",
        "cache-read-tokens",
        "cache-write-tokens",
        "reasoning-tokens",
        "total-tokens",
    ] {
        assert_eq!(provider.get(key), Some(&Json::Null), "{key}");
    }
    release_measured_job(&fixture, field(&queued, "id"));
    assert_eq!(measured_overview(&fixture.app, &fixture.cookie), overview);
    let restarted = App::open(&fixture.path, Config::new(ORIGIN)).unwrap().with_ai_backend(
        Backend::new(
            Limits { jobs: 4, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 },
            EditorLimits { contexts: 8, contexts_per_session: 4, lease: Duration::from_secs(60) },
            Arc::new(TestFactory {
                accounts: vec![fixture.account.clone()],
                blocked: false,
                control: fixture.control.clone(),
            }),
        )
        .unwrap(),
    );
    let cookie = login(&restarted, "ada@example.test");
    assert_eq!(
        measured_overview(&restarted, &cookie),
        overview,
        "durable collection does not reset with backend"
    );
    assert_eq!(
        measured_overview(&fixture.app, &fixture.other_cookie).get("providers"),
        Some(&Json::Array(vec![]))
    );
    let ledger = fs::read(fixture.path.join("ai/usage").join(format!("{}.json", fixture.account))).unwrap();
    let ledger = String::from_utf8(ledger).unwrap();
    for private in [
        "Update this design",
        "Before",
        ".private/note",
        "never-send-to-provider",
        &fixture.cookie,
        &fixture.editor,
    ] {
        assert!(!ledger.contains(private), "private metadata must not enter the ledger");
    }
}

#[test]
fn measured_usage_corruption_is_not_overwritten_and_does_not_fail_designs() {
    let fixture = Fixture::new(false);
    let queued = fixture.start();
    fixture.completed(field(&queued, "id"));
    measured_jobs(&fixture.app, &fixture.cookie, 1);
    release_measured_job(&fixture, field(&queued, "id"));
    let path = fixture.path.join("ai/usage").join(format!("{}.json", fixture.account));
    fs::write(&path, b"private-corrupt-ledger-marker").unwrap();
    let unavailable =
        fixture.app.handle(&request("GET", "/app/v1/ai/usage", Some(&fixture.cookie), Json::Null));
    assert_eq!(unavailable.status, 503);
    assert!(!String::from_utf8_lossy(&unavailable.body).contains("private-corrupt-ledger-marker"));
    let next = fixture.start();
    fixture.completed(field(&next, "id"));
    assert_eq!(fs::read(&path).unwrap(), b"private-corrupt-ledger-marker");
    assert_eq!(
        fixture.app.handle(&request("GET", "/app/v1/ai/usage", Some(&fixture.cookie), Json::Null)).status,
        503
    );
    assert_eq!(
        measured_overview(&fixture.app, &fixture.other_cookie).get("providers"),
        Some(&Json::Array(vec![]))
    );
}

#[test]
fn measured_usage_bounded_details_preserve_durable_lifetime_job_totals() {
    // Both real workers leave provider I/O together; ordinary contention must
    // serialize collection rather than permanently losing an account's usage.
    let fixture = Fixture::new(true);
    let first = fixture.start();
    let second = fixture.start();
    fixture.control.wait_until(|| fixture.control.entered_count.load(Ordering::Acquire) == 2);
    fixture.control.release();
    fixture.completed(field(&first, "id"));
    fixture.completed(field(&second, "id"));
    let overview = measured_jobs(&fixture.app, &fixture.cookie, 2);
    let first_since = overview.get("since-ms").cloned();
    release_measured_job(&fixture, field(&first, "id"));
    release_measured_job(&fixture, field(&second, "id"));
    for jobs in 3..=65 {
        let queued = fixture.start();
        fixture.completed(field(&queued, "id"));
        let overview = measured_jobs(&fixture.app, &fixture.cookie, jobs);
        assert_eq!(overview.get("since-ms"), first_since.as_ref());
        release_measured_job(&fixture, field(&queued, "id"));
    }
    let ledger = fs::read(fixture.path.join("ai/usage").join(format!("{}.json", fixture.account))).unwrap();
    let ledger = json::parse_bytes(&ledger).unwrap();
    let Some(Json::Array(recent)) = ledger.get("recent") else { panic!("bounded recent usage") };
    assert_eq!(recent.len(), 64);
    assert_eq!(
        measured_provider(&measured_overview(&fixture.app, &fixture.cookie)).get("jobs"),
        Some(&Json::Number(65.0))
    );
}

#[test]
fn ai_http_selection_job_opens_its_scope_before_the_model_and_refuses_open_and_outside_edits() {
    // Plan F through the HTTP Start: the designer's selection job names its
    // mode and roots. The session is opened with that scope before the
    // model's turn; the model's own open and an edit outside the selection
    // are refused by core, and the edit inside it is accepted in the same
    // session.
    let fixture = Fixture::new(false);
    let call = |id: &str, fields: Vec<(&str, Json)>| {
        let mut request = vec![("api", Json::Number(1.0))];
        request.extend(fields);
        ProviderEvent::ToolCall { id: id.into(), request: object(request) }
    };
    let apply = |id: &str, command: Json| {
        call(
            id,
            vec![
                ("method", text("apply")),
                ("expected_revision", text("2")),
                ("commands", Json::Array(vec![command])),
            ],
        )
    };
    *fixture.control.script.lock().unwrap() = Some(vec![
        call(
            "model-open",
            vec![
                ("method", text("open")),
                ("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(PAGE))])),
                ("scope", object(vec![("mode", text("existing"))])),
            ],
        ),
        apply("outside", set("pages/home.dsn#home@layout.flow", "vertical")),
        apply("inside", set("pages/home.dsn#home/label@content.text.value", "\"After\"")),
        ProviderEvent::Completed,
    ]);
    let mut input = start(&fixture.account, &fixture.editor);
    if let Json::Object(fields) = &mut input {
        fields.push(("mode".into(), text("selection")));
        fields.push(("roots".into(), Json::Array(vec![text("pages/home.dsn#home/label")])));
    }
    let reply = fixture.app.handle(&request("POST", "/app/v1/ai/designs", Some(&fixture.cookie), input));
    assert_eq!(reply.status, 201, "{}", String::from_utf8_lossy(&reply.body));
    let status = fixture.completed(field(&value(&reply), "id"));
    let results = fixture.control.results.lock().unwrap().clone();
    assert_eq!(results.len(), 3, "{results:?}");
    let code = |response: &Json| {
        response.get("error").and_then(|error| error.get("code")).cloned().unwrap_or(Json::Null)
    };
    assert_eq!(results[0].get("ok"), Some(&Json::Bool(false)));
    assert!(
        matches!(code(&results[0]), Json::String(code) if code == "method-not-offered" || code == "scope-locked"),
        "{}",
        results[0].to_text()
    );
    assert_eq!(results[1].get("ok"), Some(&Json::Bool(false)));
    assert_eq!(code(&results[1]), text("out-of-scope"), "{}", results[1].to_text());
    assert_eq!(results[2].get("ok"), Some(&Json::Bool(true)), "{}", results[2].to_text());
    let preview = status.get("proposal").unwrap().get("preview").unwrap().get("files").unwrap();
    let page = field(preview, "pages/home.dsn");
    assert!(page.contains("\"After\""));
    assert!(!page.contains("layout.flow"));
}

#[test]
fn ai_http_offers_a_verified_checkpoint_and_transcript_before_provider_completion() {
    let fixture = Fixture::new(true);
    *fixture.control.script.lock().unwrap() = Some(vec![
        ProviderEvent::Progress("First progress".into()),
        edit_event(),
        ProviderEvent::Progress("Second progress".into()),
        ProviderEvent::Completed,
    ]);
    let job = fixture.start();
    let id = field(&job, "id");
    fixture.control.wait_until(|| *fixture.control.entered.lock().unwrap());
    let reply = fixture.status(id, &fixture.cookie, &fixture.editor, REVISION);
    assert_eq!(reply.status, 200);
    let status = value(&reply);
    assert_eq!(field(&status, "phase"), "running");
    assert!(
        status.get("checkpoint").is_some_and(|c| c.get("sequence") == Some(&Json::Number(1.0))),
        "the verified checkpoint must be offered while the provider is still running: {}",
        status.to_text(),
    );
    let checkpoint = status.get("checkpoint").unwrap();
    assert_eq!(field(checkpoint, "revision"), REVISION);
    assert_eq!(checkpoint.get("after"), Some(&Json::Number(0.0)));
    assert!(matches!(checkpoint.get("commands"), Some(Json::Array(commands)) if !commands.is_empty()));
    assert!(
        matches!(checkpoint.get("files"), Some(Json::Object(files)) if files.iter().any(|(p,_)| p == "pages/home.dsn"))
    );
    let Some(Json::Array(transcript)) = status.get("transcript") else {
        panic!("the job must retain its bounded transcript: {}", status.to_text());
    };
    assert!(transcript.iter().any(|entry| entry.get("text") == Some(&text("First progress"))));
    assert!(transcript.iter().any(|entry| entry.get("text") == Some(&text("Second progress"))));
    let second = fixture.status(id, &fixture.cookie, &fixture.editor, REVISION);
    assert_eq!(
        value(&second).get("checkpoint"),
        Some(checkpoint),
        "polling cannot consume or replay a checkpoint"
    );
    fixture.control.release();
    let completed = fixture.completed(id);
    assert_eq!(field(&completed, "phase"), "completed");

    // An accepted hole waits in the journal; its source
    // must not replace the already verified checkpoint's file stamps.
    let pending = Fixture::new(true);
    *pending.control.script.lock().unwrap() = Some(vec![
        edit_event(),
        ProviderEvent::ToolCall {
            id: "unverified-pending".into(),
            request: object(vec![
                ("api", Json::Number(1.0)),
                ("method", text("apply")),
                ("expected_revision", text("previous-response")),
                ("commands", Json::Array(vec![set("pages/home.dsn#home/label@content.text.value", "?")])),
            ]),
        },
        ProviderEvent::Completed,
    ]);
    let job = pending.start();
    pending.control.wait_until(|| *pending.control.entered.lock().unwrap());
    let responses = pending.control.results.lock().unwrap();
    let response = responses.last().unwrap();
    assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{}", response.to_text());
    drop(responses);
    let status = value(&pending.status(field(&job, "id"), &pending.cookie, &pending.editor, REVISION));
    let checkpoint = status.get("checkpoint").expect("the preceding verified checkpoint stays offered");
    assert_eq!(checkpoint.get("sequence"), Some(&Json::Number(1.0)));
    assert_eq!(checkpoint.get("files"), completed.get("checkpoint").unwrap().get("files"));

    // Conversation retention shares the existing job byte limit, rather
    // than gaining an independent unbounded history budget.
    let limited = Fixture::configured(false, false, 8192);
    let mut events = vec![ProviderEvent::Progress("progress".repeat(128)); 20];
    events.push(edit_event());
    events.push(ProviderEvent::Completed);
    *limited.control.script.lock().unwrap() = Some(events);
    let job = limited.start();
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let status = value(&limited.status(field(&job, "id"), &limited.cookie, &limited.editor, REVISION));
        if field(&status, "phase") == "failed" {
            assert_eq!(field(status.get("failure").unwrap(), "kind"), "resource-limit");
            break;
        }
        assert!(
            Instant::now() < until,
            "retained transcript did not stop at the job limit: {}",
            status.to_text()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn checkpoint_source(response: &Json, checkpoint: &Json) -> Json {
    let mut bytes = desen_app_server::decode_files(&files()).unwrap();
    let Some(Json::Object(source)) = response.get("result").and_then(|r| r.get("files")) else {
        panic!("the real authoring apply response has files: {}", response.to_text());
    };
    for (path, content) in source {
        let content = match content {
            Json::String(text) => text.as_bytes().to_vec(),
            file => base64::decode(field(file, "base64")).unwrap(),
        };
        bytes.insert(path.clone(), content);
    }
    let Some(Json::Object(stamps)) = checkpoint.get("files") else { panic!("checkpoint stamps") };
    bytes.retain(|path, _| stamps.iter().any(|(p, _)| p == path));
    for (path, stamp) in stamps {
        let actual = desen_core::base::sha256::to_hex(&desen_core::base::sha256::sha256(&bytes[path]));
        assert_eq!(stamp, &text(&actual), "the host source is the verified checkpoint at {path}");
    }
    desen_app_server::encode_files(&bytes)
}

fn checkpoint_status(fixture: &Fixture, id: &str, revision: &str, applied: usize) -> Json {
    let reply = fixture.app.handle(&request(
        "POST",
        &format!("/app/v1/ai/designs/{id}/status"),
        Some(&fixture.cookie),
        object(vec![
            ("editor", text(&fixture.editor)),
            ("revision", text(revision)),
            ("applied", Json::Number(applied as f64)),
        ]),
    ));
    assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
    value(&reply)
}

#[test]
fn ai_http_checkpoint_cursor_waits_for_a_real_store_save_and_never_replays_a_delivered_prefix() {
    let fixture = Fixture::new(true);
    let edit = |id: &str, revision: &str, source: &str| ProviderEvent::ToolCall {
        id: id.into(),
        request: object(vec![
            ("api", Json::Number(1.0)),
            ("method", text("apply")),
            ("expected_revision", text(revision)),
            ("commands", Json::Array(vec![set("pages/home.dsn#home/label@content.text.value", source)])),
        ]),
    };
    *fixture.control.script.lock().unwrap() = Some(vec![
        edit("first", "2", "\"First checkpoint\""),
        edit("second", "previous-response", "\"Second checkpoint\""),
        ProviderEvent::Completed,
    ]);
    let mut input = start(&fixture.account, &fixture.editor);
    let Json::Object(fields) = &mut input else { unreachable!() };
    fields.push(("mode".into(), text("selection")));
    fields.push(("roots".into(), Json::Array(vec![text("pages/home.dsn#home/label")])));
    let mut opening = request("POST", "/app/v1/ai/designs", Some(&fixture.cookie), input);
    opening.headers.insert("prefer".into(), "desen-checkpoints".into());
    let started = fixture.app.handle(&opening);
    assert_eq!(started.status, 201, "{}", String::from_utf8_lossy(&started.body));
    let job = value(&started);
    let id = field(&job, "id");
    fixture.control.wait_until(|| *fixture.control.entered.lock().unwrap());
    let status = value(&fixture.status(id, &fixture.cookie, &fixture.editor, REVISION));
    let first = status.get("checkpoint").unwrap().clone();
    assert_eq!(
        first.get("sequence"),
        Some(&Json::Number(1.0)),
        "a live host must receive one outstanding delivery, not a replacement cumulative prefix: {}",
        status.to_text()
    );
    let responses = fixture.control.results.lock().unwrap().clone();
    assert_eq!(responses.len(), 2);
    let first_files = checkpoint_source(&responses[0], &first);
    let applied_body = object(vec![
        ("editor", text(&fixture.editor)),
        ("sequence", Json::Number(1.0)),
        ("expected_revision", text(REVISION)),
        ("revision", text("host-checkpoint-1")),
        ("files", first_files.clone()),
    ]);
    let applied_path = format!("/app/v1/ai/designs/{id}/applied");
    let wrong_owner = fixture.app.handle(&request(
        "POST",
        &applied_path,
        Some(&fixture.other_cookie),
        applied_body.clone(),
    ));
    assert_eq!(wrong_owner.status, 404);
    let mut forged = applied_body.clone();
    if let Json::Object(fields) = &mut forged {
        fields.iter_mut().find(|(key, _)| key == "files").unwrap().1 = files();
    }
    assert_eq!(
        fixture.app.handle(&request("POST", &applied_path, Some(&fixture.cookie), forged)).status,
        409,
        "a host cannot claim different source bytes were applied"
    );
    let applied =
        fixture.app.handle(&request("POST", &applied_path, Some(&fixture.cookie), applied_body.clone()));
    assert_eq!(applied.status, 200, "{}", String::from_utf8_lossy(&applied.body));
    assert_eq!(value(&applied).get("applied"), Some(&Json::Number(1.0)));
    let duplicate =
        fixture.app.handle(&request("POST", &applied_path, Some(&fixture.cookie), applied_body.clone()));
    assert_eq!(duplicate.status, 200, "a lost acknowledgement response can be retried");
    let late = checkpoint_status(&fixture, id, REVISION, 0);
    assert_eq!(field(&late, "phase"), "running", "an older poll cannot cancel a newer host cursor");
    assert_eq!(late.get("acknowledged"), Some(&Json::Number(0.0)));

    let project = fixture.app.handle(&request(
        "POST",
        "/app/v1/projects",
        Some(&fixture.cookie),
        object(vec![("name", text("Checkpoint save fixture")), ("files", files())]),
    ));
    assert_eq!(project.status, 201);
    let project = value(&project);
    let project_path = format!("/app/v1/projects/{}", field(&project, "id"));
    let save = |revision: &str, sequence: usize, live: &str, files: Json| {
        object(vec![
            ("revision", text(revision)),
            ("files", files),
            (
                "checkpoint",
                object(vec![
                    ("editor", text(&fixture.editor)),
                    ("job", text(id)),
                    ("sequence", Json::Number(sequence as f64)),
                    ("revision", text(live)),
                ]),
            ),
        ])
    };
    let stale = fixture.app.handle(&request(
        "PUT",
        &project_path,
        Some(&fixture.cookie),
        save("stale-store-head", 1, "host-checkpoint-1", first_files.clone()),
    ));
    assert_eq!(stale.status, 409, "a failed real Save must not advance the journal");
    assert_eq!(
        checkpoint_status(&fixture, id, "host-checkpoint-1", 1).get("acknowledged"),
        Some(&Json::Number(0.0))
    );
    let saved = fixture.app.handle(&request(
        "PUT",
        &project_path,
        Some(&fixture.cookie),
        save(field(&project, "revision"), 1, "host-checkpoint-1", first_files),
    ));
    assert_eq!(saved.status, 200, "{}", String::from_utf8_lossy(&saved.body));
    let saved = value(&saved);
    assert_eq!(
        checkpoint_status(&fixture, id, "host-checkpoint-1", 1).get("acknowledged"),
        Some(&Json::Number(0.0)),
        "queueing a real receipt is not yet a core acknowledgement while the provider I/O is blocked"
    );
    fixture.control.release();
    let until = Instant::now() + Duration::from_secs(5);
    let second = loop {
        let status = checkpoint_status(&fixture, id, "host-checkpoint-1", 1);
        if status.get("acknowledged") == Some(&Json::Number(1.0))
            && status.get("checkpoint").and_then(|c| c.get("sequence")) == Some(&Json::Number(2.0))
        {
            break status.get("checkpoint").unwrap().clone();
        }
        assert!(
            Instant::now() < until,
            "the worker did not acknowledge Save and deliver the next checkpoint: {}",
            status.to_text()
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    let duplicate_after_save =
        fixture.app.handle(&request("POST", &applied_path, Some(&fixture.cookie), applied_body));
    assert_eq!(
        duplicate_after_save.status, 200,
        "the last applied receipt remains idempotent after core ACK and the next offer"
    );
    assert_eq!(second.get("after"), Some(&Json::Number(1.0)));
    assert_eq!(field(&second, "revision"), "host-checkpoint-1");
    let Some(Json::Array(commands)) = second.get("commands") else { panic!("typed checkpoint commands") };
    assert_eq!(
        commands.iter().filter(|c| c.get("op") == Some(&text("set"))).count(),
        1,
        "the first checkpoint's edit cannot replay"
    );
    let second_files = checkpoint_source(&responses[1], &second);
    let applied = fixture.app.handle(&request(
        "POST",
        &applied_path,
        Some(&fixture.cookie),
        object(vec![
            ("editor", text(&fixture.editor)),
            ("sequence", Json::Number(2.0)),
            ("expected_revision", text("host-checkpoint-1")),
            ("revision", text("host-checkpoint-2")),
            ("files", second_files.clone()),
        ]),
    ));
    assert_eq!(applied.status, 200, "{}", String::from_utf8_lossy(&applied.body));
    let other_project = fixture.app.handle(&request(
        "POST",
        "/app/v1/projects",
        Some(&fixture.cookie),
        object(vec![("name", text("Another checkpoint project")), ("files", files())]),
    ));
    let other_project = value(&other_project);
    let wrong_project = fixture.app.handle(&request(
        "PUT",
        &format!("/app/v1/projects/{}", field(&other_project, "id")),
        Some(&fixture.cookie),
        save(field(&other_project, "revision"), 2, "host-checkpoint-2", second_files.clone()),
    ));
    assert_eq!(wrong_project.status, 409, "the first successful Save binds later receipts to that project");
    let saved_again = fixture.app.handle(&request(
        "PUT",
        &project_path,
        Some(&fixture.cookie),
        save(field(&saved, "revision"), 2, "host-checkpoint-2", second_files.clone()),
    ));
    assert_eq!(saved_again.status, 200, "{}", String::from_utf8_lossy(&saved_again.body));
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let status = checkpoint_status(&fixture, id, "host-checkpoint-2", 2);
        if status.get("acknowledged") == Some(&Json::Number(2.0)) {
            break;
        }
        assert!(
            Instant::now() < until,
            "terminal Session dropped before the final real Save acknowledgement: {}",
            status.to_text()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let reopened = fixture.app.handle(&request("GET", &project_path, Some(&fixture.cookie), Json::Null));
    assert_eq!(reopened.status, 200);
    assert_eq!(value(&reopened).get("files"), Some(&second_files));
    let released = fixture.app.handle(&request(
        "POST",
        &format!("/app/v1/ai/designs/{id}/release"),
        Some(&fixture.cookie),
        object(vec![("editor", text(&fixture.editor))]),
    ));
    assert_eq!(released.status, 204);

    // These exercise later safety branches on GREEN. The base RED of this
    // test is the earlier replacement of the first outstanding delivery.
    for ending in ["cancel", "stale", "pending-cancel", "pending-stale"] {
        let interrupted = Fixture::new(true);
        let mut events = vec![edit_event()];
        if ending.starts_with("pending-") {
            events.push(ProviderEvent::ToolCall {
                id: "pending".into(),
                request: object(vec![
                    ("api", Json::Number(1.0)),
                    ("method", text("apply")),
                    ("expected_revision", text("previous-response")),
                    ("commands", Json::Array(vec![set("pages/home.dsn#home/label@content.text.value", "?")])),
                ]),
            });
        }
        events.push(ProviderEvent::Completed);
        *interrupted.control.script.lock().unwrap() = Some(events);
        let mut opening = request(
            "POST",
            "/app/v1/ai/designs",
            Some(&interrupted.cookie),
            start(&interrupted.account, &interrupted.editor),
        );
        opening.headers.insert("prefer".into(), "desen-checkpoints".into());
        let started = interrupted.app.handle(&opening);
        assert_eq!(started.status, 201);
        let started = value(&started);
        let id = field(&started, "id");
        interrupted.control.wait_until(|| *interrupted.control.entered.lock().unwrap());
        if ending.starts_with("pending-") {
            interrupted.control.release();
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                let status = checkpoint_status(&interrupted, id, REVISION, 0);
                if field(&status, "phase") == "failed" {
                    assert_eq!(field(status.get("failure").unwrap(), "kind"), "invalid-proposal");
                    assert_eq!(
                        status.get("checkpoint").unwrap().get("sequence"),
                        Some(&Json::Number(1.0)),
                        "the prior verified end remains recoverable"
                    );
                    break;
                }
                assert!(
                    Instant::now() < until,
                    "pending source cannot be marked Completed: {}",
                    status.to_text()
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let terminal = if ending.ends_with("cancel") {
            value(&interrupted.app.handle(&request(
                "POST",
                &format!("/app/v1/ai/designs/{id}/cancel"),
                Some(&interrupted.cookie),
                object(vec![("editor", text(&interrupted.editor))]),
            )))
        } else {
            checkpoint_status(&interrupted, id, "unrelated-human-edit", 0)
        };
        assert_eq!(field(&terminal, "phase"), if ending.ends_with("cancel") { "cancelled" } else { "stale" });
        assert_eq!(terminal.get("checkpoint"), Some(&Json::Null));
        assert_eq!(terminal.get("acknowledged"), Some(&Json::Number(0.0)));
        let forbidden = interrupted.app.handle(&request(
            "POST",
            &format!("/app/v1/ai/designs/{id}/applied"),
            Some(&interrupted.cookie),
            object(vec![
                ("editor", text(&interrupted.editor)),
                ("sequence", Json::Number(1.0)),
                ("expected_revision", text(REVISION)),
                ("revision", text("late-host-apply")),
                ("files", files()),
            ]),
        ));
        assert_eq!(forbidden.status, 409, "late host work cannot revive cancelled or stale delivery");
        interrupted.control.release();
    }
}
