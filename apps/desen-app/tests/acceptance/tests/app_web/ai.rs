//! The authored App crosses real bindings into a scratch account backend.
//! The provider below is an explicit test transport, not a live model pilot.

use super::*;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use desen_app_server::ai::accounts::{AuthContext, Disconnection, Login, LoginPhase};
use desen_app_server::ai::http::{
    Availability, Backend, Connection, EditorLimits, Factory, Model, ProviderStatus,
};
use desen_app_server::ai::{Failure, FailureKind, Generation, Limits, Provider, ProviderEvent, Transport};
use desen_core::base::archive::{Archive, Entry};
use desen_core::base::json::{self, Json};
use desen_core::value::Value;

const LABEL: &str = "pages/home.dsn#home/label";
const ASSET: &[u8] = include_bytes!("../../fixtures/publication.png");

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(name, value)| (name.into(), value)).collect())
}

fn text(value: &str) -> Json {
    Json::String(value.into())
}

struct TestFactory(Arc<Mutex<Option<String>>>);

impl TestFactory {
    fn require_account(&self, account: &str) -> Result<(), Failure> {
        if self.0.lock().unwrap().as_deref() == Some(account) {
            Ok(())
        } else {
            Err(Failure::new(FailureKind::Permission))
        }
    }
}

impl Factory for TestFactory {
    fn providers(&self, account: &str) -> Result<Vec<ProviderStatus>, Failure> {
        self.require_account(account)?;
        Ok(vec![ProviderStatus { provider: Provider::ChatGpt, availability: Availability::Ready }])
    }

    fn connections(&self, account: &str) -> Result<Vec<Connection>, Failure> {
        self.require_account(account)?;
        Ok(vec![Connection {
            revoked: None,
            id: "fixture-connection".into(),
            label: "Fixture account".into(),
            provider: Provider::ChatGpt,
            models: vec![Model { id: "fixture-model".into(), label: "Fixture model".into() }],
        }])
    }

    fn transport(&self, account: &str, connection: &str) -> Result<Box<dyn Transport + Send>, Failure> {
        self.require_account(account)?;
        if connection != "fixture-connection" {
            return Err(Failure::new(FailureKind::Permission));
        }
        Ok(Box::new(TestTransport { account: account.into(), revision: None, sent: false }))
    }
}

struct TestTransport {
    account: String,
    revision: Option<String>,
    sent: bool,
}

impl Transport for TestTransport {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure> {
        if account == self.account && connection == "fixture-connection" && model == "fixture-model" {
            Ok(Provider::ChatGpt)
        } else {
            Err(Failure::new(FailureKind::Permission))
        }
    }

    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        assert!(!generation.is_cancelled());
        self.revision = Some(generation.authoring_revision.into());
        Ok(())
    }

    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        if self.sent {
            return Ok(Some(ProviderEvent::Completed));
        }
        self.sent = true;
        Ok(Some(ProviderEvent::ToolCall {
            id: "fixture-edit".into(),
            request: object(vec![
                ("api", Json::Number(1.)),
                ("method", text("apply")),
                ("expected_revision", text(self.revision.as_ref().unwrap())),
                (
                    "commands",
                    Json::Array(vec![object(vec![
                        ("op", text("set")),
                        ("target", text(&format!("{LABEL}@content.text.value"))),
                        ("value", text("After")),
                    ])]),
                ),
            ]),
        }))
    }

    fn tool_result(&mut self, id: &str, response: &Json) -> Result<(), Failure> {
        assert_eq!(id, "fixture-edit");
        assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{response:?}");
        Ok(())
    }

    fn cancel(&mut self) -> Result<(), Failure> {
        Ok(())
    }
}

fn project() -> Vec<u8> {
    Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/ai-ui\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec(),
        },
        Entry {
            path: "pages/home.dsn".into(),
            bytes: b"page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n\n  // Keep the human note.\n  thing label\n    content.text.value: \"Before\"\n".to_vec(),
        },
        Entry { path: "assets/images/proof.png".into(), bytes: ASSET.to_vec() },
    ])
    .unwrap()
    .to_bytes()
}

fn launch(configured: bool) -> Direct {
    launch_with_lease(configured, Duration::from_secs(60))
}

fn launch_with_lease(configured: bool, lease: Duration) -> Direct {
    let app = archive();
    let bindings = support::cloud::bindings(&app).unwrap();
    let cloud = if configured {
        let owner = Arc::new(Mutex::new(None));
        let backend = Backend::new(
            Limits { jobs: 2, jobs_per_scope: 1, steps: 8, bytes: 128 * 1024 },
            EditorLimits { contexts: 2, contexts_per_session: 2, lease },
            Arc::new(TestFactory(owner.clone())),
        )
        .unwrap();
        let cloud = support::cloud::Cloud::with_ai_backend(backend);
        let Some(Json::String(id)) = cloud.account.get("id") else { panic!("authenticated account") };
        *owner.lock().unwrap() = Some(id.clone());
        cloud
    } else {
        support::cloud::Cloud::new()
    };
    let mut p = Direct::launch_blank_with_cloud(app, Vec::new(), environment(), Some(bindings), Some(cloud));
    p.open_project(&project());
    p.select(LABEL);
    press(&mut p, "AI design");
    p
}

fn press(p: &mut Direct, label: &str) {
    let control = p.named_control("button", label);
    p.press(control);
}

fn document(p: &mut Direct) -> Value {
    p.engine.state(ROOT, "document").unwrap()
}

fn completed(p: &mut Direct) -> bool {
    let Some(Value::Record(job)) = p.engine.state(ROOT, "aiJob") else { return false };
    assert_ne!(job.get("phase"), Some(&Value::symbol("failed")), "{job:?}");
    job.get("phase") == Some(&Value::symbol("completed"))
}

fn generate(p: &mut Direct) {
    choose(p);
    press(p, "Generate proposal");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !completed(p) {
        assert!(Instant::now() < deadline, "the test transport did not complete");
        std::thread::yield_now();
        press(p, "Refresh status");
    }
}

fn choose(p: &mut Direct) {
    press(p, "Check providers");
    press(p, "ChatGPT · Fixture account");
    press(p, "Fixture model");
    let prompt = p.named_control("textbox", "AI design request");
    p.commit(prompt, "Change the heading to After");
}

#[test]
fn unconfigured_ai_shows_the_real_binding_error_without_inventing_a_connection() {
    let mut p = launch(false);
    let before = document(&mut p);
    press(&mut p, "Check providers");
    assert!(p.cloud.as_ref().unwrap().requests.iter().any(|request| request.url.ends_with("/ai/providers")));
    let reply = p.cloud.as_mut().unwrap().api("GET", "/app/v1/ai/connections", Json::Null);
    assert_eq!(reply.status, 503);
    let body = json::parse_bytes(&reply.body).unwrap();
    let Some(Json::String(message)) = body.get("message") else { panic!("backend failure message") };
    assert!(p.tree().nodes.values().any(|node| node.role == "alert" && node.name == *message));
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::None));
    press(&mut p, "Generate proposal");
    assert!(!p.cloud.as_ref().unwrap().requests.iter().any(|request| request.url.ends_with("/ai/designs")));
    assert!(document(&mut p).same(&before));
}

#[test]
fn test_transport_proposal_crosses_catalog_binding_apply_account_save_and_one_undo() {
    let mut p = launch(true);
    let before = document(&mut p);
    generate(&mut p);
    assert!(document(&mut p).same(&before), "generation is a separate proposal");
    press(&mut p, "Apply proposal");
    let after = document(&mut p);
    assert!(!after.same(&before));
    press(&mut p, "Save now");
    let Some(Value::Record(cloud)) = p.engine.state(ROOT, "cloud") else { panic!("open account project") };
    let Some(Value::Text(id)) = cloud.get("id") else { panic!("project id") };
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 200);
    let snapshot = json::parse_bytes(&reply.body).unwrap();
    let files = desen_app_server::decode_files(snapshot.get("files").unwrap()).unwrap();
    let page = std::str::from_utf8(files.get("pages/home.dsn").unwrap()).unwrap();
    assert!(page.contains("\"After\"") && page.contains("// Keep the human note."), "{page}");
    assert_eq!(files.get("assets/images/proof.png").unwrap(), ASSET);
    p.select_root_caption("pages/home.dsn#home");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert!(document(&mut p).same(&before), "one undo restores the exact pre-proposal document");
}

#[test]
fn a_human_property_edit_prevents_the_authored_app_from_applying_an_old_proposal() {
    let mut p = launch(true);
    generate(&mut p);
    p.enter("content.text.value", "\"Human change\"");
    let human = document(&mut p);
    press(&mut p, "Apply proposal");
    assert!(document(&mut p).same(&human));
    assert!(p.tree().nodes.values().any(|node| node.name.contains("This proposal cannot be applied")));
}

fn click(p: &mut Direct, label: &str) -> desen_frame::TickOutput {
    let control = p.named_control("button", label);
    p.reveal_sidebar_control(control);
    let (x, y) = p.center(control);
    p.click(x, y)
}

fn request(out: &desen_frame::TickOutput, suffix: &str) -> desen_frame::HttpRequest {
    out.requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::Http(request) if request.url.ends_with(suffix) => Some(request.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {suffix} in {:?}", out.requests))
}

fn respond(p: &mut Direct, replies: Vec<desen_frame::Response>) -> desen_frame::TickOutput {
    for reply in replies {
        p.t += 1.0;
        p.engine.send(Message { t: p.t, body: MessageBody::Response(reply) });
    }
    p.tick()
}

#[test]
fn cancelling_before_the_start_reply_closes_the_real_context_and_ignores_the_late_job() {
    let mut p = launch(true);
    choose(&mut p);
    let before = document(&mut p);
    let mut cloud = p.cloud.take().unwrap();
    let open = request(&click(&mut p, "Generate proposal"), "/ai/editors");
    let start = request(&respond(&mut p, cloud.respond(&open)), "/ai/designs");
    let late = cloud.respond(&start);
    let close = request(&click(&mut p, "Cancel generation"), "/close");
    respond(&mut p, cloud.respond(&close));
    respond(&mut p, late);
    assert_eq!(p.engine.state(ROOT, "aiLease"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiJob"), Some(Value::None));
    assert!(document(&mut p).same(&before));
    assert!(!p.tree().nodes.values().any(|node| node.role == "button" && node.name == "Apply proposal"));
    p.cloud = Some(cloud);
    generate(&mut p);
    press(&mut p, "Dismiss proposal");
}

#[test]
fn a_shorter_real_auth_limited_grant_waits_for_its_next_absolute_renewal_time() {
    // The real account lifetime is one day. A longer host lease is clamped to
    // its decreasing remaining lifetime; frame time does not expire the server.
    let mut p = launch_with_lease(true, Duration::from_secs(2 * 24 * 60 * 60));
    generate(&mut p);
    let Some(Value::Record(lease)) = p.engine.state(ROOT, "aiLease") else { panic!("open lease") };
    let Some(Value::Number(grant)) = lease.get("lease-ms") else { panic!("actual grant") };
    assert!(*grant > 0. && *grant <= 24. * 60. * 60. * 1000.);
    let renewals = |p: &Direct| {
        p.cloud.as_ref().unwrap().requests.iter().filter(|request| request.url.ends_with("/renew")).count()
    };
    let before = renewals(&p);
    p.t += grant / 2.0;
    p.tick();
    assert_eq!(renewals(&p), before + 1, "one request at the captured renewal time");
    p.tick();
    assert_eq!(renewals(&p), before + 1, "a changed grant must not immediately trigger another request");
    press(&mut p, "Dismiss proposal");
}

#[test]
fn leaving_the_editor_before_the_start_reply_closes_its_context() {
    let mut p = launch(true);
    choose(&mut p);
    let mut cloud = p.cloud.take().unwrap();
    let open = request(&click(&mut p, "Generate proposal"), "/ai/editors");
    let start = request(&respond(&mut p, cloud.respond(&open)), "/ai/designs");
    let late = cloud.respond(&start);
    let close = request(&click(&mut p, "Your projects"), "/close");
    respond(&mut p, cloud.respond(&close));
    respond(&mut p, late);
    assert!(!p.tree().nodes.values().any(|node| node.role == "button" && node.name == "Apply proposal"));
    let requests = p.tick().requests;
    assert!(!requests.iter().any(
        |request| matches!(request, desen_frame::Request::Http(request) if request.url.ends_with("/renew"))
    ));
    p.cloud = Some(cloud);
    p.tick();
    p.named_control("button", "Refresh");
}

#[derive(Default)]
struct AuthControl {
    login: Mutex<Option<(AuthContext, Login)>>,
    connected: std::sync::atomic::AtomicBool,
    approved: std::sync::atomic::AtomicBool,
    cancellations: std::sync::atomic::AtomicUsize,
}

struct AuthFactory {
    base: TestFactory,
    control: Arc<AuthControl>,
}

impl Factory for AuthFactory {
    fn providers(&self, account: &str) -> Result<Vec<ProviderStatus>, Failure> {
        self.base.providers(account)
    }

    fn connections(&self, account: &str) -> Result<Vec<Connection>, Failure> {
        self.base.require_account(account)?;
        if self.control.connected.load(std::sync::atomic::Ordering::Acquire) {
            let mut connections = self.base.connections(account)?;
            // Identical human labels still identify different provider accounts.
            connections.push(Connection {
                id: "fixture-claude-connection".into(),
                label: "Fixture account".into(),
                provider: Provider::Claude,
                models: vec![Model {
                    id: "fixture-claude-model".into(),
                    label: "Fixture Claude model".into(),
                }],
            });
            Ok(connections)
        } else {
            Ok(Vec::new())
        }
    }

    fn transport(&self, account: &str, connection: &str) -> Result<Box<dyn Transport + Send>, Failure> {
        if !self.control.connected.load(std::sync::atomic::Ordering::Acquire) {
            return Err(Failure::new(FailureKind::Reauthentication));
        }
        self.base.transport(account, connection)
    }

    fn begin_login(&self, context: AuthContext, provider: Provider) -> Result<Login, Failure> {
        self.base.require_account(&context.account)?;
        context.require_active()?;
        let login = Login {
            id: "chatgpt-0123456789abcdef0123456789abcdef".into(),
            provider,
            phase: LoginPhase::Pending,
            authorization_url: (provider == Provider::ChatGpt)
                .then(|| "https://auth.fixture.test/sign-in?state=fixture".into()),
            user_code: None,
            connection: None,
            failure: None,
        };
        *self.control.login.lock().unwrap() = Some((context, login.clone()));
        Ok(login)
    }

    fn login_status(&self, context: &AuthContext, id: &str) -> Result<Login, Failure> {
        self.base.require_account(&context.account)?;
        let mut stored = self.control.login.lock().unwrap();
        let (owner, login) = stored.as_mut().ok_or_else(|| Failure::new(FailureKind::Missing))?;
        if owner.session != context.session || login.id != id {
            return Err(Failure::new(FailureKind::Missing));
        }
        owner.require_active()?;
        if login.phase == LoginPhase::Pending
            && self.control.approved.load(std::sync::atomic::Ordering::Acquire)
        {
            login.phase = LoginPhase::Connected;
            login.authorization_url = None;
            login.connection = Some("fixture-connection".into());
            self.control.connected.store(true, std::sync::atomic::Ordering::Release);
        }
        Ok(login.clone())
    }

    fn cancel_login(&self, context: &AuthContext, id: &str) -> Result<(), Failure> {
        self.base.require_account(&context.account)?;
        let mut stored = self.control.login.lock().unwrap();
        let (owner, login) = stored.as_mut().ok_or_else(|| Failure::new(FailureKind::Missing))?;
        if owner.session != context.session || login.id != id {
            return Err(Failure::new(FailureKind::Missing));
        }
        self.control.cancellations.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        if login.phase == LoginPhase::Connected {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        if login.phase == LoginPhase::Pending {
            login.phase = LoginPhase::Cancelled;
        }
        Ok(())
    }

    fn disconnect(&self, account: &str, connection: &str) -> Result<Disconnection, Failure> {
        self.base.require_account(account)?;
        if connection != "fixture-connection" {
            return Err(Failure::new(FailureKind::Missing));
        }
        self.control.connected.store(false, std::sync::atomic::Ordering::Release);
        Ok(Disconnection { remote_confirmed: true })
    }
}

fn launch_auth() -> (Direct, Arc<AuthControl>) {
    let app = archive();
    let bindings = support::cloud::bindings(&app).unwrap();
    let owner = Arc::new(Mutex::new(None));
    let control = Arc::new(AuthControl::default());
    let backend = Backend::new(
        Limits { jobs: 2, jobs_per_scope: 1, steps: 8, bytes: 128 * 1024 },
        EditorLimits { contexts: 2, contexts_per_session: 2, lease: Duration::from_secs(60) },
        Arc::new(AuthFactory { base: TestFactory(owner.clone()), control: control.clone() }),
    )
    .unwrap();
    let cloud = support::cloud::Cloud::with_ai_backend(backend);
    let Some(Json::String(id)) = cloud.account.get("id") else { panic!("authenticated account") };
    *owner.lock().unwrap() = Some(id.clone());
    let mut p = Direct::launch_blank_with_cloud(app, Vec::new(), environment(), Some(bindings), Some(cloud));
    p.open_project(&project());
    p.select(LABEL);
    press(&mut p, "AI design");
    (p, control)
}

#[test]
fn subscription_login_opens_only_on_a_gesture_and_reloads_the_account_catalog() {
    let (mut p, control) = launch_auth();
    let before = document(&mut p);
    let out = click(&mut p, "Sign in with ChatGPT");
    assert!(!out.requests.iter().any(|r| matches!(r, desen_frame::Request::OpenUrl { .. })));
    assert!(p.cloud.as_ref().unwrap().requests.iter().any(|r| r.url.ends_with("/ai/auth")));
    let out = click(&mut p, "Continue in browser");
    assert!(out.requests.iter().any(|r| matches!(r, desen_frame::Request::OpenUrl { url } if url == "https://auth.fixture.test/sign-in?state=fixture")));
    control.approved.store(true, std::sync::atomic::Ordering::Release);
    press(&mut p, "Check connection");
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::None));
    p.named_control("button", "ChatGPT · Fixture account");
    assert!(document(&mut p).same(&before));
}

#[test]
fn cancelling_after_the_provider_connected_reports_the_race_and_ignores_the_late_reply() {
    let (mut p, control) = launch_auth();
    let before = document(&mut p);
    press(&mut p, "Sign in with Claude");
    assert!(!p.tree().nodes.values().any(|node| node.role == "button" && node.name == "Continue in browser"));
    let mut cloud = p.cloud.take().unwrap();
    let status = request(&click(&mut p, "Check connection"), "/status");
    control.approved.store(true, std::sync::atomic::Ordering::Release);
    let late = cloud.respond(&status);
    let cancel = request(&click(&mut p, "Cancel sign-in"), "/cancel");
    let catalog = request(&respond(&mut p, cloud.respond(&cancel)), "/ai/connections");
    respond(&mut p, cloud.respond(&catalog));
    respond(&mut p, late);
    assert_eq!(p.engine.state(ROOT, "aiLogin"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::None));
    assert_eq!(control.cancellations.load(std::sync::atomic::Ordering::Acquire), 1);
    assert_eq!(
        p.engine.state(ROOT, "aiAuthNotice"),
        Some(Value::text("Cancellation could not be confirmed. Check your connected accounts."))
    );
    assert!(control.connected.load(std::sync::atomic::Ordering::Acquire));
    p.named_control("button", "ChatGPT · Fixture account");
    assert!(document(&mut p).same(&before));
    p.cloud = Some(cloud);
}

#[test]
fn pending_login_cancellation_waits_for_the_backend_confirmation() {
    let (mut p, control) = launch_auth();
    press(&mut p, "Sign in with Claude");
    let mut cloud = p.cloud.take().unwrap();
    let cancel = request(&click(&mut p, "Cancel sign-in"), "/cancel");
    assert_ne!(p.engine.state(ROOT, "aiLogin"), Some(Value::None));
    assert_ne!(p.engine.state(ROOT, "aiAuthNotice"), Some(Value::text("Sign-in cancelled.")));
    respond(&mut p, cloud.respond(&cancel));
    assert_eq!(p.engine.state(ROOT, "aiLogin"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiAuthNotice"), Some(Value::text("Sign-in cancelled.")));
    assert!(!control.connected.load(std::sync::atomic::Ordering::Acquire));
    assert_eq!(control.cancellations.load(std::sync::atomic::Ordering::Acquire), 1);
    p.cloud = Some(cloud);
}

#[test]
fn disconnecting_an_account_closes_the_editor_before_revocation_and_clears_the_proposal() {
    let (mut p, control) = launch_auth();
    let before = document(&mut p);
    press(&mut p, "Sign in with ChatGPT");
    control.approved.store(true, std::sync::atomic::Ordering::Release);
    press(&mut p, "Check connection");
    generate(&mut p);
    press(&mut p, "Disconnect account");
    let requests = &p.cloud.as_ref().unwrap().requests;
    let close = requests.iter().rposition(|r| r.url.ends_with("/close")).unwrap();
    let disconnect = requests.iter().rposition(|r| r.url.ends_with("/disconnect")).unwrap();
    assert!(close < disconnect);
    assert_eq!(p.engine.state(ROOT, "aiLease"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiJob"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::None));
    assert!(!control.connected.load(std::sync::atomic::Ordering::Acquire));
    assert!(!p.tree().nodes.values().any(|node| node.role == "button" && node.name == "Apply proposal"));
    assert!(document(&mut p).same(&before));
}

fn control_disabled(p: &Direct, label: &str) -> Option<String> {
    let id = p.named_control("button", label);
    let identity = p.engine.identity(id).unwrap();
    state(p.tree().node(&identity), "disabled").map(str::to_owned)
}

fn usage_reply(request: &desen_frame::HttpRequest, body: Json) -> Vec<desen_frame::Response> {
    use desen_frame::{Header, Response, ResponsePart};
    vec![
        Response {
            request: request.id,
            part: ResponsePart::Head {
                status: 200,
                headers: vec![Header { name: "Content-Type".into(), value: "application/json".into() }],
            },
        },
        Response { request: request.id, part: ResponsePart::Chunk { bytes: body.to_text().into_bytes() } },
        Response { request: request.id, part: ResponsePart::End },
    ]
}

fn usage_fixture() -> Json {
    json::parse(
        r#"{
          "since-ms": 1000, "updated-ms": 2000,
          "providers": [{
            "provider": "chatgpt", "availability": "partial", "jobs": 2,
            "reported-jobs": 1, "partial-jobs": 1,
            "input-tokens": 120, "uncached-input-tokens": 80,
            "output-tokens": 17, "cache-read-tokens": 40,
            "cache-write-tokens": 0, "reasoning-tokens": 3,
            "total-tokens": 137, "limits": [],
            "usage-url": "https://chatgpt.com/settings/usage"
          }, {
            "provider": "claude", "availability": "unavailable", "jobs": 0,
            "reported-jobs": 0, "partial-jobs": 0,
            "input-tokens": null, "uncached-input-tokens": null,
            "output-tokens": null, "cache-read-tokens": null,
            "cache-write-tokens": null, "reasoning-tokens": null,
            "total-tokens": null,
            "limits": [{"connection": "fixture-claude-connection", "state": "warning",
              "window": "five-hour", "utilization": 0.25,
              "resets-at-ms": 3600000, "observed-at-ms": 2000}],
            "usage-url": "https://claude.ai/settings/usage"
          }], "quotas": []
        }"#,
    )
    .unwrap()
}

#[test]
fn usage_modal_fetches_the_authenticated_binding_without_changing_the_design_or_proposal() {
    let mut p = launch(true);
    press(&mut p, "Tokens & limits");
    assert!(p.tree().nodes.values().any(|node| node.name == "No measured usage yet"));
    press(&mut p, "Close usage");
    generate(&mut p);
    let before = document(&mut p);
    let job = p.engine.state(ROOT, "aiJob").unwrap();
    press(&mut p, "Tokens & limits");
    assert!(p.cloud.as_ref().unwrap().requests.iter().any(|request| request.url.ends_with("/ai/usage")));
    p.named_control("dialog", "Tokens & limits");
    assert!(document(&mut p).same(&before));
    assert!(p.engine.state(ROOT, "aiJob").unwrap().same(&job));
    press(&mut p, "Close usage");
    assert!(!p.tree().nodes.values().any(|node| node.role == "dialog" && node.name == "Tokens & limits"));
    assert!(p.engine.state(ROOT, "aiJob").unwrap().same(&job));
    press(&mut p, "Apply proposal");
    assert!(!document(&mut p).same(&before), "the proposal still applies after inspecting usage");
}

#[test]
fn usage_modal_keeps_reported_tokens_separate_from_absent_quota_and_unreported_tokens() {
    let mut p = launch(true);
    let trigger = p.named_control("button", "Tokens & limits");
    let cloud = p.cloud.take().unwrap();
    let out = click(&mut p, "Tokens & limits");
    let get = request(&out, "/ai/usage");
    respond(&mut p, usage_reply(&get, usage_fixture()));
    p.named_control("dialog", "Tokens & limits");
    let names = p.tree().nodes.values().map(|node| node.name.as_str()).collect::<Vec<_>>();
    assert!(names.iter().any(|name| name.contains("137")), "reported total is not input plus cache twice");
    assert!(names.iter().any(|name| name.contains("25%")), "a provider-reported window can be shown");
    assert!(names.iter().any(|name| name.contains("Not reported")), "missing tokens remain unknown");
    assert!(names.iter().any(|name| name.contains("Measured by Desen App")));
    assert!(names.iter().any(|name| name.contains("Provider-reported limits")));
    assert!(!names.iter().any(|name| name.contains("/app/v1/ai")), "transport routes stay in bindings");
    p.save("ai-usage-modal-fixture");
    let dialog = p.named_control("dialog", "Tokens & limits");
    let scope = p.engine.identity(dialog).unwrap();
    for shift in [false, false, false, false, true, true, true, true] {
        p.key_with("Tab", Modifiers { shift, ..Modifiers::default() });
        p.tick();
        let focused = p.engine.focused().and_then(|id| p.engine.identity(id)).unwrap();
        assert!(focused == scope || focused.starts_with(&format!("{scope}/")), "{focused}");
    }
    p.key_with("Escape", Modifiers::default());
    p.tick();
    assert!(!p.tree().nodes.values().any(|node| node.role == "dialog" && node.name == "Tokens & limits"));
    assert_eq!(p.engine.focused(), Some(trigger), "closing restores focus to its real opener");
    p.cloud = Some(cloud);
}

#[test]
fn closing_usage_cancels_the_request_and_ignores_a_late_reply_after_reopening() {
    let mut p = launch(true);
    let before = document(&mut p);
    let cloud = p.cloud.take().unwrap();
    let old = request(&click(&mut p, "Tokens & limits"), "/ai/usage");
    let closed = click(&mut p, "Close usage");
    assert!(closed.requests.iter().any(|request| matches!(request,
        desen_frame::Request::RequestCancel { id } | desen_frame::Request::HttpCancel { id }
            if *id == old.id)));
    let new = request(&click(&mut p, "Tokens & limits"), "/ai/usage");
    assert_ne!(old.id, new.id);
    respond(&mut p, usage_reply(&old, usage_fixture()));
    assert_eq!(p.engine.state(ROOT, "aiUsage"), Some(Value::None));
    respond(&mut p, usage_reply(&new, usage_fixture()));
    assert_ne!(p.engine.state(ROOT, "aiUsage"), Some(Value::None));
    p.named_control("dialog", "Tokens & limits");
    assert!(document(&mut p).same(&before));
    p.cloud = Some(cloud);
}

fn quota_fixture(quotas: &str) -> Json {
    let mut value = usage_fixture();
    let Json::Object(fields) = &mut value else { panic!("the usage fixture is an object") };
    let (_, field) = fields.iter_mut().find(|(name, _)| name == "quotas").unwrap();
    *field = json::parse(quotas).unwrap();
    value
}

fn assert_quota_bar(p: &Direct, label: &str, fraction: f64) {
    let bar = p.named_control("progressbar", label);
    let identity = p.engine.identity(bar).unwrap();
    let fill = p.engine.find(&format!("{identity}/fill")).expect("a reported percentage is drawn");
    let track = p.engine.bounds(bar).unwrap();
    let drawn = p.engine.bounds(fill).unwrap();
    assert!(track.width > 0.0);
    assert!((drawn.width / track.width - fraction).abs() < 1e-8, "{label}: {drawn:?} of {track:?}");
}

#[test]
fn account_quotas_render_real_windows_buckets_and_proportional_bars_separately_from_job_tokens() {
    let mut p = launch(true);
    let before = document(&mut p);
    let cloud = p.cloud.take().unwrap();
    let get = request(&click(&mut p, "Tokens & limits"), "/ai/usage");
    let body = quota_fixture(
        r#"[
          {"provider":"chatgpt","connection":"fixture-gpt","label":"Fixture account",
           "bucket":"Standard","status":"available","source":"Fixture ChatGPT quota",
           "observed-at-ms":2000,"failure":null,"windows":[
             {"id":"gpt-primary","window":"five-hour","label":null,"duration-minutes":300,
              "utilization":0.25,"resets-at-ms":1893456000000,"status":"available"},
             {"id":"gpt-weekly","window":"seven-day","label":null,"duration-minutes":10080,
              "utilization":0.625,"resets-at-ms":1893542400000,"status":"available"}]},
          {"provider":"chatgpt","connection":"fixture-gpt","label":"Fixture account",
           "bucket":"Extra","status":"available","source":"Fixture ChatGPT quota",
           "observed-at-ms":2000,"failure":null,"windows":[
             {"id":"extra-primary","window":"five-hour","label":null,"duration-minutes":300,
              "utilization":0.1,"resets-at-ms":1893456000000,"status":"available"}]},
          {"provider":"claude","connection":"fixture-claude","label":"Fixture Claude account",
           "bucket":null,"status":"available","source":"Fixture Claude quota",
           "observed-at-ms":3000,"failure":null,"windows":[
             {"id":"claude-primary","window":"five-hour","label":null,"duration-minutes":300,
              "utilization":0.8,"resets-at-ms":1893456000000,"status":"available"},
             {"id":"claude-weekly","window":"seven-day","label":null,"duration-minutes":10080,
              "utilization":0.4,"resets-at-ms":1893542400000,"status":"available"},
             {"id":"claude-oauth-apps","window":"seven-day","label":"OAuth apps weekly",
              "duration-minutes":10080,"utilization":0.55,"resets-at-ms":1893542400000,
              "status":"available"},
             {"id":"claude-sonnet","window":"seven-day-sonnet","label":"Sonnet weekly",
              "duration-minutes":10080,"utilization":0.3,"resets-at-ms":1893542400000,
              "status":"available"}]}
        ]"#,
    );
    respond(&mut p, usage_reply(&get, body));
    p.named_control("group", "Account quotas");
    for label in [
        "ChatGPT · Fixture account · Standard quota",
        "ChatGPT · Fixture account · Extra quota",
        "Claude · Fixture Claude account quota",
    ] {
        p.named_control("group", label);
    }
    for (label, fraction) in [
        ("5-hour window: 25% used", 0.25),
        ("Weekly window: 62.5% used", 0.625),
        ("5-hour window: 10% used", 0.1),
        ("5-hour window: 80% used", 0.8),
        ("Weekly window: 40% used", 0.4),
        ("OAuth apps weekly: 55% used", 0.55),
        ("Sonnet weekly: 30% used", 0.3),
    ] {
        assert_quota_bar(&p, label, fraction);
    }
    let bars = p.tree().nodes.values().filter(|node| node.role == "progressbar").collect::<Vec<_>>();
    assert_eq!(bars.len(), 8, "every account bucket has both required windows and all reported extras");
    assert!(bars.iter().any(|node| node.name == "Weekly window: Not reported"));
    let names = p.tree().nodes.values().map(|node| node.name.as_str()).collect::<Vec<_>>();
    assert!(names.contains(&"Resets 2030-1-1 0:0 UTC"));
    assert!(names.contains(&"Source: Fixture ChatGPT quota"));
    assert!(names.contains(&"Source: Fixture Claude quota"));
    assert!(names.contains(&"Observed 1970-1-1 0:0 UTC"));
    assert!(names.contains(&"Total tokens: 137"), "quota percentages never replace measured job tokens");
    assert!(!names.iter().any(|name| name.contains("/app/v1/ai")));
    assert!(document(&mut p).same(&before));
    p.cloud = Some(cloud);
}

#[test]
fn account_quotas_distinguish_missing_stale_unavailable_and_reported_zero_after_refresh() {
    let mut p = launch(true);
    let before = document(&mut p);
    let cloud = p.cloud.take().unwrap();
    let initial = request(&click(&mut p, "Tokens & limits"), "/ai/usage");
    respond(&mut p, usage_reply(&initial, quota_fixture("[]")));
    p.named_control("group", "Account quotas");
    p.named_control("group", "ChatGPT account quota");
    p.named_control("group", "Claude account quota");
    let bars = p.tree().nodes.values().filter(|node| node.role == "progressbar").collect::<Vec<_>>();
    assert_eq!(bars.len(), 4, "5-hour and weekly rows remain present without a provider report");
    assert!(bars.iter().all(|node| node.name.ends_with(": Not reported")));
    for bar in bars {
        assert!(p.engine.find(&format!("{}/fill", bar.id)).is_none(), "unknown is not a zero bar");
    }
    let refresh = request(&click(&mut p, "Refresh usage"), "/ai/usage");
    assert_ne!(initial.id, refresh.id);
    let body = quota_fixture(
        r#"[
          {"provider":"chatgpt","connection":"fixture-gpt","label":"Fixture account",
           "bucket":null,"status":"available","source":"Fixture ChatGPT quota",
           "observed-at-ms":2000,"failure":null,"windows":[
             {"id":"zero","window":"five-hour","label":null,"duration-minutes":300,
              "utilization":0,"resets-at-ms":1893456000000,"status":"available"},
             {"id":"expired","window":"seven-day","label":null,"duration-minutes":10080,
              "utilization":0.7,"resets-at-ms":1000,"status":"stale"}]},
          {"provider":"claude","connection":"fixture-claude","label":"Fixture Claude account",
           "bucket":null,"status":"unavailable","source":"Fixture Claude quota",
           "observed-at-ms":null,"failure":{"kind":"reauthentication","http-status":401,
             "provider-code":"private-provider-code","request-id":"private-request-id"},
           "windows":[]}
        ]"#,
    );
    respond(&mut p, usage_reply(&refresh, body));
    assert_quota_bar(&p, "5-hour window: 0% used", 0.0);
    assert_quota_bar(&p, "Weekly window: Last reported 70%", 0.7);
    let names = p.tree().nodes.values().map(|node| node.name.as_str()).collect::<Vec<_>>();
    assert!(names.contains(&"This observation has expired. Refresh for current quota."));
    assert!(names.contains(&"Sign in again to refresh quota."));
    assert!(!names.contains(&"Weekly window: 70% used"), "an expired observation is not current usage");
    assert!(
        !names
            .iter()
            .any(|name| name.contains("private-provider-code") || name.contains("private-request-id"))
    );
    assert_eq!(p.tree().nodes.values().filter(|node| node.role == "progressbar").count(), 4);
    assert!(document(&mut p).same(&before));
    p.cloud = Some(cloud);
}

fn deliver(p: &mut Direct, bodies: Vec<MessageBody>) -> desen_frame::TickOutput {
    for body in bodies {
        p.t += 1.0;
        p.engine.send(Message { t: p.t, body });
    }
    p.tick()
}

#[test]
fn connected_accounts_refresh_without_a_second_check_and_distinguish_provider_labels() {
    let (mut p, control) = launch_auth();
    let before = document(&mut p);
    let provider_checks = p
        .cloud
        .as_ref()
        .unwrap()
        .requests
        .iter()
        .filter(|request| request.url.ends_with("/ai/providers"))
        .count();
    p.cloud.as_mut().unwrap().hold.push("/ai/connections".into());
    press(&mut p, "Sign in with ChatGPT");
    control.approved.store(true, std::sync::atomic::Ordering::Release);
    press(&mut p, "Check connection");
    let loading_guidance = p.tree().nodes.values().any(|node| node.name == "Updating AI. Please wait.");
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::None));
    let catalog = p.cloud.as_mut().unwrap().release_ending("/ai/connections");
    deliver(&mut p, catalog);
    assert_eq!(
        p.cloud
            .as_ref()
            .unwrap()
            .requests
            .iter()
            .filter(|request| request.url.ends_with("/ai/providers"))
            .count(),
        provider_checks,
        "connected auth refreshes the catalog without another Check providers gesture"
    );
    p.named_control("button", "ChatGPT · Fixture account");
    p.named_control("button", "Claude · Fixture account");
    assert!(loading_guidance, "the held catalog explains why generation is busy");
    assert_eq!(control_disabled(&p, "Generate proposal"), Some("true".into()));
    press(&mut p, "ChatGPT · Fixture account");
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::text("fixture-connection")));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::None));
    press(&mut p, "Fixture model");
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::text("fixture-model")));
    press(&mut p, "Claude · Fixture account");
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::text("fixture-claude-connection")));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::None), "a provider switch clears the old model");
    assert_eq!(control_disabled(&p, "Generate proposal"), Some("true".into()));
    press(&mut p, "Fixture Claude model");
    let prompt = p.named_control("textbox", "AI design request");
    p.commit(prompt, "Change the heading to After");
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::text("fixture-claude-model")));
    assert_eq!(control_disabled(&p, "Generate proposal"), Some("false".into()));
    assert!(p.tree().nodes.values().any(|node| node.name == "Ready to generate a proposal."));
    assert!(document(&mut p).same(&before));
}

/// The polling regressions accept the old account label only during setup, so
/// their original-source failure is specifically the missing automatic request.
fn queued_generation_for_polling() -> Direct {
    let mut p = launch(true);
    let account = if p.tree().nodes.values().any(|node| node.name == "ChatGPT · Fixture account") {
        "ChatGPT · Fixture account"
    } else {
        "Fixture account"
    };
    press(&mut p, account);
    press(&mut p, "Fixture model");
    let prompt = p.named_control("textbox", "AI design request");
    p.commit(prompt, "Change the heading to After");
    press(&mut p, "Generate proposal");
    let Some(Value::Record(job)) = p.engine.state(ROOT, "aiJob") else { panic!("queued real backend job") };
    assert_eq!(job.get("phase"), Some(&Value::symbol("queued")));
    p
}

fn has_status(out: &desen_frame::TickOutput) -> bool {
    out.requests.iter().any(|request| {
        matches!(
            request,
            desen_frame::Request::Http(request)
                if request.url.contains("/ai/designs/") && request.url.ends_with("/status")
        )
    })
}

fn first_automatic_status(p: &mut Direct) -> desen_frame::HttpRequest {
    // The client clock advances independently of the backend's real Instant.
    p.t += 900.0;
    assert!(!has_status(&p.tick()), "the initial poll waits for its interval");
    p.t += 1200.0;
    let out = p.tick();
    let count = out
        .requests
        .iter()
        .filter(|request| {
            matches!(
                request,
                desen_frame::Request::Http(request)
                    if request.url.contains("/ai/designs/") && request.url.ends_with("/status")
            )
        })
        .count();
    assert_eq!(count, 1, "one automatic status request after the interval, without Refresh status");
    request(&out, "/status")
}

#[test]
fn usage_modal_keeps_automatic_generation_polling_and_completion_active() {
    let mut p = queued_generation_for_polling();
    let before = document(&mut p);
    let lease = p.engine.state(ROOT, "aiLease").unwrap();
    press(&mut p, "Tokens & limits");
    p.named_control("dialog", "Tokens & limits");
    let mut cloud = p.cloud.take().unwrap();
    let poll = first_automatic_status(&mut p);
    let replies = completed_status_response(&mut cloud, &poll);
    respond(&mut p, replies);
    assert!(completed(&mut p), "the editor receives completion while its visual panes are disabled");
    assert!(p.engine.state(ROOT, "aiLease").unwrap().same(&lease));
    assert!(document(&mut p).same(&before));
    p.named_control("dialog", "Tokens & limits");
    p.cloud = Some(cloud);
    press(&mut p, "Close usage");
    p.named_control("button", "Apply proposal");
    press(&mut p, "Dismiss proposal");
}

fn completed_status_response(
    cloud: &mut support::cloud::Cloud,
    status: &desen_frame::HttpRequest,
) -> Vec<desen_frame::Response> {
    // Only query the real backend. No authored state or response JSON is forged.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let replies = cloud.respond(status);
        let phase = replies.iter().find_map(|reply| match &reply.part {
            desen_frame::ResponsePart::Chunk { bytes } => {
                let body = json::parse_bytes(bytes).unwrap();
                match body.get("phase") {
                    Some(Json::String(phase)) => Some(phase.clone()),
                    _ => None,
                }
            }
            _ => None,
        });
        assert_ne!(phase.as_deref(), Some("failed"), "the fixture provider failed: {replies:?}");
        if phase.as_deref() == Some("completed") {
            return replies;
        }
        assert!(Instant::now() < deadline, "the actual fixture worker did not complete: {replies:?}");
        std::thread::yield_now();
    }
}

#[test]
fn active_generation_polls_after_two_seconds_without_overlap_and_stops_on_completion() {
    let mut p = queued_generation_for_polling();
    let before = document(&mut p);
    let Some(Value::Record(job)) = p.engine.state(ROOT, "aiJob") else { panic!("real job") };
    let editor = job.get("editor").cloned().unwrap();
    let revision = p.engine.state(EDITOR_ROOT, "aiRevision").unwrap();
    let mut cloud = p.cloud.take().unwrap();
    let poll = first_automatic_status(&mut p);
    let Some(desen_frame::HttpBody::Bytes(bytes)) = &poll.body else { panic!("status request JSON") };
    let body = json::parse_bytes(bytes).unwrap();
    let Value::Text(editor) = editor else { panic!("server editor id") };
    let Value::Text(revision) = revision else { panic!("current authored revision") };
    assert_eq!(body.get("editor"), Some(&text(&editor)));
    assert_eq!(body.get("revision"), Some(&text(&revision)));
    let completed_reply = completed_status_response(&mut cloud, &poll);
    for _ in 0..3 {
        p.t += 2100.0;
        assert!(!has_status(&p.tick()), "an unanswered status handle prevents overlapping polls");
    }
    assert!(!has_status(&respond(&mut p, completed_reply)));
    assert!(completed(&mut p));
    p.named_control("button", "Apply proposal");
    for _ in 0..3 {
        p.t += 2100.0;
        assert!(!has_status(&p.tick()), "completed proposals stop polling");
    }
    assert!(document(&mut p).same(&before), "polling only delivers a separate proposal");
    p.cloud = Some(cloud);
    press(&mut p, "Dismiss proposal");
}

#[test]
fn closing_or_unmounting_an_active_poll_ignores_its_late_completion_and_stops_polling() {
    for leave in ["AI design", "Your projects"] {
        let mut p = queued_generation_for_polling();
        let mut cloud = p.cloud.take().unwrap();
        let poll = first_automatic_status(&mut p);
        let late = completed_status_response(&mut cloud, &poll);
        let close = request(&click(&mut p, leave), "/close");
        respond(&mut p, cloud.respond(&close));
        assert!(!has_status(&respond(&mut p, late)));
        for field in ["aiLease", "aiJob"] {
            assert!(
                matches!(p.engine.state(ROOT, field), None | Some(Value::None)),
                "{leave} clears {field} or unmounts its owner"
            );
        }
        assert!(!p.tree().nodes.values().any(|node| node.role == "button" && node.name == "Apply proposal"));
        for _ in 0..3 {
            p.t += 2100.0;
            let out = p.tick();
            assert!(!has_status(&out), "{leave} ends automatic polling");
            assert!(!out.requests.iter().any(|request| matches!(
                request,
                desen_frame::Request::Http(request) if request.url.ends_with("/renew")
            )));
        }
        p.cloud = Some(cloud);
    }
}
