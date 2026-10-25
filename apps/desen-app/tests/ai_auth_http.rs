//! Account sign-in routes use real App sessions and a test-only provider.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use desen_app_server::ai::accounts::{AuthContext, Disconnection, Login, LoginPhase};
use desen_app_server::ai::http::{Availability, Backend, Connection, EditorLimits, Factory, ProviderStatus};
use desen_app_server::ai::providers::Providers;
use desen_app_server::ai::{Failure, FailureKind, Limits, Provider, Transport};
use desen_app_server::http::{Reply, Request};
use desen_app_server::{App, Config, CookieSecurity, MAX_AUTH_BODY_BYTES};
use desen_core::base::json::{self, Json};

const ORIGIN: &str = "http://127.0.0.1:8000";
const CALLBACK: &str = "/app/v1/ai/test-callback";
const PASSWORD: &str = "fixture password with spaces";
static NEXT: AtomicU64 = AtomicU64::new(1);

struct Attempt {
    context: AuthContext,
    phase: LoginPhase,
}

#[derive(Default)]
struct TestFactory {
    next: AtomicU64,
    attempts: Mutex<BTreeMap<String, Attempt>>,
    callbacks: Mutex<Vec<String>>,
}

impl TestFactory {
    fn login(id: &str, phase: LoginPhase) -> Login {
        Login {
            id: id.into(),
            provider: Provider::ChatGpt,
            phase,
            authorization_url: (phase == LoginPhase::Pending)
                .then(|| format!("https://identity.example.test/authorize?state={id}")),
            user_code: None,
            connection: (phase == LoginPhase::Connected).then(|| id.into()),
            failure: None,
        }
    }

    fn owned<'a>(
        attempts: &'a mut BTreeMap<String, Attempt>,
        context: &AuthContext,
        id: &str,
    ) -> Result<&'a mut Attempt, Failure> {
        context.require_active()?;
        attempts
            .get_mut(id)
            .filter(|entry| {
                entry.context.account == context.account && entry.context.session == context.session
            })
            .ok_or_else(|| Failure::new(FailureKind::Missing))
    }
}

impl Factory for TestFactory {
    fn providers(&self, _: &str) -> Result<Vec<ProviderStatus>, Failure> {
        Ok(vec![ProviderStatus { provider: Provider::ChatGpt, availability: Availability::Ready }])
    }

    fn connections(&self, account: &str) -> Result<Vec<Connection>, Failure> {
        Ok(self
            .attempts
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, entry)| entry.context.account == account && entry.phase == LoginPhase::Connected)
            .map(|(id, _)| Connection {
                revoked: None,
                id: id.clone(),
                label: "Fixture account".into(),
                provider: Provider::ChatGpt,
                models: Vec::new(),
            })
            .collect())
    }

    fn transport(&self, _: &str, _: &str) -> Result<Box<dyn Transport + Send>, Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }

    fn begin_login(&self, context: AuthContext, provider: Provider) -> Result<Login, Failure> {
        context.require_active()?;
        assert_eq!(provider, Provider::ChatGpt);
        let id = format!("chatgpt-{:032x}", self.next.fetch_add(1, Ordering::Relaxed));
        self.attempts.lock().unwrap().insert(id.clone(), Attempt { context, phase: LoginPhase::Pending });
        Ok(Self::login(&id, LoginPhase::Pending))
    }

    fn login_status(&self, context: &AuthContext, id: &str) -> Result<Login, Failure> {
        let mut attempts = self.attempts.lock().unwrap();
        let entry = Self::owned(&mut attempts, context, id)?;
        Ok(Self::login(id, entry.phase))
    }

    fn cancel_login(&self, context: &AuthContext, id: &str) -> Result<(), Failure> {
        let mut attempts = self.attempts.lock().unwrap();
        let entry = Self::owned(&mut attempts, context, id)?;
        entry.phase = LoginPhase::Cancelled;
        Ok(())
    }

    fn disconnect(&self, account: &str, id: &str) -> Result<Disconnection, Failure> {
        let mut attempts = self.attempts.lock().unwrap();
        let entry = attempts
            .get_mut(id)
            .filter(|entry| entry.context.account == account && entry.phase == LoginPhase::Connected)
            .ok_or_else(|| Failure::new(FailureKind::Permission))?;
        entry.phase = LoginPhase::Cancelled;
        Ok(Disconnection { remote_confirmed: false })
    }

    fn callback_path(&self) -> Option<String> {
        Some(CALLBACK.into())
    }

    fn complete_login(&self, query: &str) -> Result<(), Failure> {
        self.callbacks.lock().unwrap().push(query.into());
        let fields = query.split('&').filter_map(|part| part.split_once('=')).collect::<Vec<_>>();
        let id = fields
            .iter()
            .find_map(|(name, value)| (*name == "state").then_some(*value))
            .ok_or_else(|| Failure::new(FailureKind::InvalidRequest))?;
        if fields.len() != 2 || !fields.contains(&("code", "fixture%2Bcode")) {
            return Err(Failure::new(FailureKind::InvalidRequest));
        }
        let mut attempts = self.attempts.lock().unwrap();
        let entry = attempts.get_mut(id).ok_or_else(|| Failure::new(FailureKind::Missing))?;
        entry.context.require_active()?;
        if entry.phase != LoginPhase::Pending {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        entry.phase = LoginPhase::Connected;
        Ok(())
    }
}

struct Fixture {
    path: PathBuf,
    app: App,
    factory: Arc<TestFactory>,
    cookie: String,
    other: String,
}

impl Fixture {
    fn new(configured: bool, origin: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "desen-auth-http-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut config = Config::new(origin);
        if origin == ORIGIN {
            config.cookie_security = CookieSecurity::LoopbackDevelopment;
        }
        let app = App::open(&path, config).unwrap();
        App::create_account(&path, "ada@example.test", "Ada", PASSWORD).unwrap();
        App::create_account(&path, "lin@example.test", "Lin", PASSWORD).unwrap();
        let factory = Arc::new(TestFactory::default());
        let adapter: Option<Arc<dyn Factory>> = configured.then(|| factory.clone() as Arc<dyn Factory>);
        let backend = Backend::new(
            Limits { jobs: 2, jobs_per_scope: 1, steps: 8, bytes: 64 << 10 },
            EditorLimits { contexts: 2, contexts_per_session: 1, lease: Duration::from_secs(60) },
            Arc::new(Providers::new(adapter, None)),
        )
        .unwrap();
        let app = app.with_ai_backend(backend);
        let cookie = login(&app, origin, "ada@example.test");
        let other = login(&app, origin, "lin@example.test");
        Self { path, app, factory, cookie, other }
    }

    fn begin(&self) -> String {
        let reply = self.app.handle(&request(
            "POST",
            "/app/v1/ai/auth",
            Some(&self.cookie),
            "{\"provider\":\"chatgpt\"}",
        ));
        assert_eq!(reply.status, 201, "{}", String::from_utf8_lossy(&reply.body));
        field(&value(&reply), "id").into()
    }

    fn status(&self, id: &str, cookie: &str, body: &str) -> Reply {
        self.app.handle(&request("POST", &format!("/app/v1/ai/auth/{id}/status"), Some(cookie), body))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn request(method: &str, target: &str, cookie: Option<&str>, body: &str) -> Request {
    let mut headers =
        BTreeMap::from([("host".into(), "127.0.0.1:8000".into()), ("origin".into(), ORIGIN.into())]);
    if !body.is_empty() {
        headers.insert("content-type".into(), "application/json".into());
    }
    if let Some(cookie) = cookie {
        headers.insert("cookie".into(), cookie.into());
    }
    Request {
        method: method.into(),
        target: target.into(),
        headers,
        body: body.as_bytes().to_vec(),
        peer: Some(Ipv4Addr::LOCALHOST.into()),
    }
}

fn callback(id: &str) -> Request {
    let mut request = request("GET", &format!("{CALLBACK}?code=fixture%2Bcode&state={id}"), None, "");
    request.headers.insert("origin".into(), "https://identity.example.test".into());
    request.headers.insert("sec-fetch-site".into(), "cross-site".into());
    request.headers.insert("sec-fetch-mode".into(), "navigate".into());
    request.headers.insert("sec-fetch-dest".into(), "document".into());
    request
}

fn login(app: &App, origin: &str, email: &str) -> String {
    let mut request = request(
        "POST",
        "/app/v1/login",
        None,
        &format!("{{\"email\":\"{email}\",\"password\":\"{PASSWORD}\"}}"),
    );
    request.headers.insert("host".into(), origin.split_once("://").unwrap().1.into());
    request.headers.insert("origin".into(), origin.into());
    let reply = app.handle(&request);
    assert_eq!(reply.status, 200);
    reply.headers.iter().find(|(name, _)| name == "Set-Cookie").unwrap().1.split(';').next().unwrap().into()
}

fn value(reply: &Reply) -> Json {
    json::parse_bytes(&reply.body).unwrap()
}

fn field<'a>(value: &'a Json, key: &str) -> &'a str {
    match value.get(key).unwrap() {
        Json::String(value) => value,
        _ => panic!("{key} is not text"),
    }
}

#[test]
fn auth_routes_require_the_real_account_and_initiating_session() {
    let f = Fixture::new(true, ORIGIN);
    let anonymous = request("POST", "/app/v1/ai/auth", None, "{\"provider\":\"chatgpt\"}");
    assert_eq!(f.app.preflight(&anonymous).unwrap_err().status, 401);
    assert_eq!(f.app.handle(&anonymous).status, 401);
    assert!(f.factory.attempts.lock().unwrap().is_empty());
    for body in ["{}", "{\"provider\":\"other\"}", "{\"provider\":\"chatgpt\",\"token\":\"secret\"}"] {
        assert_eq!(f.app.handle(&request("POST", "/app/v1/ai/auth", Some(&f.cookie), body)).status, 400);
    }
    let id = f.begin();
    let status = value(&f.status(&id, &f.cookie, ""));
    assert_eq!(field(&status, "phase"), "pending");
    assert_eq!(field(&status, "provider"), "chatgpt");
    assert_eq!(status.get("user-code"), Some(&Json::Null));
    assert_eq!(status.get("connection"), Some(&Json::Null));
    let Json::Object(fields) = &status else { panic!("login object") };
    assert_eq!(fields.len(), 7);
    for key in ["account", "session", "access-token", "refresh-token", "deadline"] {
        assert!(status.get(key).is_none(), "private provider context: {key}");
    }
    let same_account = login(&f.app, ORIGIN, "ada@example.test");
    for cookie in [&f.other, &same_account] {
        assert_eq!(f.status(&id, cookie, "{}").status, 404);
        assert_eq!(
            f.app.handle(&request("POST", &format!("/app/v1/ai/auth/{id}/cancel"), Some(cookie), "")).status,
            404
        );
    }
    assert_eq!(f.status(&id, &f.cookie, "{\"provider\":\"claude\"}").status, 400);
    assert_eq!(f.status(&id, &f.cookie, "{}").status, 200);
    assert_eq!(
        f.app.handle(&request("GET", &format!("/app/v1/ai/auth/{id}/status"), Some(&f.cookie), "")).status,
        405
    );
    assert_eq!(
        f.app.handle(&request("POST", &format!("/app/v1/ai/auth/{id}/cancel"), Some(&f.cookie), "{}")).status,
        204
    );
    assert_eq!(field(&value(&f.status(&id, &f.cookie, "")), "phase"), "cancelled");
    assert_eq!(f.app.handle(&callback(&id)).status, 400, "cancelled sign-in cannot connect later");
}

#[test]
fn callback_is_cookie_free_one_use_and_does_not_echo_codes() {
    let f = Fixture::new(true, ORIGIN);
    let id = f.begin();
    let request = callback(&id);
    assert!(f.app.preflight(&request).is_ok());
    let reply = f.app.handle(&request);
    assert_eq!(reply.status, 200);
    assert_eq!(f.factory.callbacks.lock().unwrap().as_slice(), &[format!("code=fixture%2Bcode&state={id}")]);
    let message = String::from_utf8(reply.body).unwrap();
    assert!(!message.contains("fixture"));
    assert!(!message.contains(&id));
    assert!(!reply.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("set-cookie")));
    let status = value(&f.status(&id, &f.cookie, "{}"));
    assert_eq!(field(&status, "phase"), "connected");
    assert_eq!(field(&status, "connection"), id);
    assert_eq!(f.app.handle(&request).status, 400, "callback state is one use");
    let mut protected = request.clone();
    protected.target = "/app/v1/ai/connections".into();
    assert_eq!(f.app.preflight(&protected).unwrap_err().status, 403);
    assert_eq!(f.app.handle(&protected).status, 403);
}

#[test]
fn callback_exception_rejects_wrong_host_method_body_peer_and_query_shape_before_provider_work() {
    let f = Fixture::new(true, ORIGIN);
    let id = f.begin();
    let valid = callback(&id);
    let mut cases = Vec::new();
    let mut bad = valid.clone();
    bad.headers.insert("host".into(), "foreign.example.test".into());
    cases.push((bad, 403));
    let mut bad = valid.clone();
    bad.peer = Some(Ipv4Addr::new(203, 0, 113, 7).into());
    cases.push((bad, 403));
    let mut bad = valid.clone();
    bad.method = "POST".into();
    cases.push((bad, 405));
    let mut bad = valid.clone();
    bad.body = b"{}".to_vec();
    cases.push((bad, 400));
    let mut bad = valid.clone();
    bad.headers.insert("content-length".into(), "1".into());
    cases.push((bad, 400));
    let mut bad = valid.clone();
    bad.headers.insert("sec-fetch-mode".into(), "cors".into());
    cases.push((bad, 400));
    let mut bad = valid.clone();
    bad.headers.insert("sec-fetch-dest".into(), "iframe".into());
    cases.push((bad, 400));
    let mut bad = valid.clone();
    bad.target.push_str("#fragment");
    cases.push((bad, 400));
    let mut bad = valid.clone();
    bad.target.push('\n');
    cases.push((bad, 400));
    let mut bad = valid.clone();
    bad.target = format!("{CALLBACK}?code={}", "x".repeat(MAX_AUTH_BODY_BYTES));
    cases.push((bad, 413));
    let mut bad = valid.clone();
    bad.target = format!("{CALLBACK}-other?code=fixture%2Bcode&state={id}");
    cases.push((bad, 403));
    for (request, expected) in cases {
        assert_eq!(
            f.app.preflight(&request).unwrap_err().status,
            expected,
            "{} {}",
            request.method,
            request.target
        );
        assert_eq!(f.app.handle(&request).status, expected);
    }
    assert!(f.factory.callbacks.lock().unwrap().is_empty());
    assert_eq!(f.app.handle(&valid).status, 200, "rejected requests did not consume the pending sign-in");
}

#[test]
fn logout_revokes_the_pending_callback_without_revoking_another_session() {
    let f = Fixture::new(true, ORIGIN);
    let first = f.begin();
    let other_session = login(&f.app, ORIGIN, "ada@example.test");
    let begin =
        f.app.handle(&request("POST", "/app/v1/ai/auth", Some(&other_session), "{\"provider\":\"chatgpt\"}"));
    assert_eq!(begin.status, 201);
    let second = field(&value(&begin), "id").to_owned();
    assert_eq!(f.app.handle(&request("POST", "/app/v1/logout", Some(&f.cookie), "")).status, 204);
    assert_eq!(f.status(&first, &f.cookie, "").status, 401);
    assert_eq!(f.app.handle(&callback(&first)).status, 400);
    assert_eq!(field(&value(&f.status(&second, &other_session, "")), "phase"), "pending");
    assert_eq!(f.app.handle(&callback(&second)).status, 200);
}

#[test]
fn native_download_grants_and_ai_logins_share_session_revocation_without_losing_other_devices() {
    let f = Fixture::new(true, ORIGIN);
    let first_login = f.begin();
    let second_cookie = login(&f.app, ORIGIN, "ada@example.test");
    let second_login =
        f.app.handle(&request("POST", "/app/v1/ai/auth", Some(&second_cookie), "{\"provider\":\"chatgpt\"}"));
    assert_eq!(second_login.status, 201);
    let second_login = field(&value(&second_login), "id").to_owned();
    let files = Json::Object(vec![
        ("package.dsn".into(), Json::String("desen 1\n\npackage acme/session-union\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".into())),
        ("pages/home.dsn".into(), Json::String("page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n".into())),
    ]);
    let body =
        Json::Object(vec![("name".into(), Json::String("Session union".into())), ("files".into(), files)]);
    let created = f.app.handle(&request("POST", "/app/v1/projects", Some(&f.cookie), &body.to_text()));
    assert_eq!(created.status, 201);
    let project = field(&value(&created), "id").to_owned();
    let links = [&f.cookie, &second_cookie].map(|cookie| {
        let reply = f.app.handle(&request(
            "GET",
            &format!("/app/v1/projects/{project}/export-link"),
            Some(cookie),
            "",
        ));
        assert_eq!(reply.status, 200);
        let link = field(&value(&reply), "url").strip_prefix(ORIGIN).unwrap().to_owned();
        assert!(link.starts_with("/app/v1/downloads/"));
        let download = request("GET", &link, None, "");
        assert!(f.app.preflight(&download).is_ok());
        assert_eq!(f.app.handle(&download).status, 200);
        link
    });
    assert_eq!(f.app.handle(&request("POST", "/app/v1/logout", Some(&f.cookie), "")).status, 204);
    assert_eq!(f.app.handle(&request("GET", &links[0], None, "")).status, 401);
    assert_eq!(f.app.handle(&callback(&first_login)).status, 400);
    assert_eq!(f.app.handle(&request("GET", &links[1], None, "")).status, 200);
    assert_eq!(f.app.handle(&callback(&second_login)).status, 200);
}

#[test]
fn disconnect_uses_the_verified_owner_and_preserves_remote_confirmation() {
    let f = Fixture::new(true, ORIGIN);
    let id = f.begin();
    assert_eq!(f.app.handle(&callback(&id)).status, 200);
    let target = format!("/app/v1/ai/connections/{id}/disconnect");
    assert_eq!(f.app.handle(&request("POST", &target, Some(&f.other), "{}")).status, 403);
    assert_eq!(field(&value(&f.status(&id, &f.cookie, "")), "phase"), "connected");
    let reply = f.app.handle(&request("POST", &target, Some(&f.cookie), ""));
    assert_eq!(reply.status, 200);
    assert_eq!(value(&reply), Json::Object(vec![("remote-confirmed".into(), Json::Bool(false))]));
    let catalog = f.app.handle(&request("GET", "/app/v1/ai/connections", Some(&f.cookie), ""));
    assert_eq!(catalog.status, 200);
    assert_eq!(value(&catalog), Json::Array(Vec::new()));
}

#[test]
fn unconfigured_provider_stays_unconfigured_and_public_origins_have_no_loopback_exception() {
    let f = Fixture::new(false, ORIGIN);
    let reply =
        f.app.handle(&request("POST", "/app/v1/ai/auth", Some(&f.cookie), "{\"provider\":\"chatgpt\"}"));
    assert_eq!(reply.status, 503);
    assert_eq!(field(&value(&reply), "kind"), "unconfigured");
    assert!(f.factory.attempts.lock().unwrap().is_empty());
    let public = Fixture::new(true, "https://app.example.test");
    let mut request = callback("chatgpt-00000000000000000000000000000000");
    request.headers.insert("host".into(), "app.example.test".into());
    assert_eq!(public.app.preflight(&request).unwrap_err().status, 403);
    assert_eq!(public.app.handle(&request).status, 403);
    assert!(public.factory.callbacks.lock().unwrap().is_empty());
}
