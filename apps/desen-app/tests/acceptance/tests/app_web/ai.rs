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
        Ok(Box::new(TestTransport { account: account.into(), revision: None, step: 0, heading: "After" }))
    }
}

struct TestTransport {
    account: String,
    revision: Option<String>,
    step: u8,
    heading: &'static str,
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
        if generation.prompt == "Change the heading to Again" {
            self.heading = "Again";
        }
        Ok(())
    }

    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        self.step += 1;
        if self.step == 1 {
            return Ok(Some(ProviderEvent::Progress("Updating the heading".into())));
        }
        if self.step > 2 {
            return Ok(Some(ProviderEvent::Completed));
        }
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
                        ("value", text(self.heading)),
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
    choose_add(&mut p);
    p
}

/// The toolbar's Add tool: the AI prompt takes the place of its buttons.
fn choose_add(p: &mut Direct) {
    let add = p.engine.find(&format!("{EDITOR_ROOT}/.stage/toolbar/.add")).expect("the Add tool");
    p.press(add);
}

fn press(p: &mut Direct, label: &str) {
    let control = p.named_control("button", label);
    p.press(control);
}

const PROMPT: &str = "AI design request";

/// A visible control of the running editor, not of a canvas drawing; none
/// when it is absent, so a missing control fails its own assertion.
fn find_control(p: &Direct, role: &str, name: &str) -> Option<u64> {
    let drawn = format!("{EDITOR_ROOT}/.stage/workspace/");
    let nodes = p
        .tree()
        .nodes
        .values()
        .filter(|node| node.role == role && node.name == name && !node.id.starts_with(&drawn))
        .collect::<Vec<_>>();
    assert!(nodes.len() <= 1, "at most one visible {role} named {name}; found {}", nodes.len());
    nodes.first().and_then(|node| p.engine.find(&node.id))
}

/// The single model dropdown: named "Model" until a model is chosen.
fn model_dropdown(p: &Direct) -> Option<u64> {
    let drawn = format!("{EDITOR_ROOT}/.stage/workspace/");
    let nodes = p
        .tree()
        .nodes
        .values()
        .filter(|node| {
            node.role == "button"
                && (node.name == "Model" || node.name.starts_with("Model: "))
                && !node.id.starts_with(&drawn)
        })
        .collect::<Vec<_>>();
    assert!(nodes.len() <= 1, "one model dropdown; found {}", nodes.len());
    nodes.first().and_then(|node| p.engine.find(&node.id))
}

fn bounds(p: &Direct, thing: u64) -> desen_core::layout::Rect {
    p.engine.bounds(thing).expect("laid out")
}

/// Writes `prompt` into the AI prompt and sends it with Enter.
fn send(p: &mut Direct, prompt: &str) -> desen_frame::TickOutput {
    let field = find_control(p, "textbox", PROMPT).expect("the AI prompt input");
    let (x, y) = p.center(field);
    p.click(x, y);
    assert_eq!(p.engine.focused(), Some(field), "the prompt has focus");
    p.key_with("a", Modifiers { ctrl: true, ..Modifiers::default() });
    p.input(InputKind::Text(TextEvent::Insert { text: prompt.into() }));
    p.key_with("Enter", Modifiers::default());
    p.tick()
}

/// Opens the single model list and picks `label` from it.
fn choose_model(p: &mut Direct, label: &str) {
    let dropdown = model_dropdown(p).expect("the model dropdown");
    p.press(dropdown);
    press(p, label);
}

fn open_chat(p: &mut Direct) {
    if find_control(p, "dialog", "AI chat").is_none() {
        press(p, "Chat");
    }
}

/// A pending sign-in is checked by the editor itself, without a check button.
fn poll_login(p: &mut Direct) {
    for _ in 0..2 {
        p.t += 2100.0;
        p.tick();
    }
}

fn document(p: &mut Direct) -> Value {
    p.engine.state(ROOT, "document").unwrap()
}

fn completed(p: &mut Direct) -> bool {
    let Some(Value::Record(job)) = p.engine.state(ROOT, "aiJob") else { return false };
    assert_ne!(job.get("phase"), Some(&Value::symbol("failed")), "{job:?}");
    job.get("phase") == Some(&Value::symbol("completed"))
}

fn delivered(p: &mut Direct) -> bool {
    if !completed(p) {
        return false;
    }
    let Some(Value::Record(job)) = p.engine.state(ROOT, "aiJob") else { return false };
    job.get("checkpoint") == Some(&Value::None) && job.get("applied") == job.get("acknowledged")
}

fn finish_generation(p: &mut Direct) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !delivered(p) {
        assert!(Instant::now() < deadline, "the real checkpoint did not reach its durable acknowledgement");
        std::thread::yield_now();
        p.t += 2100.0;
        p.tick();
    }
}

/// Waits for the real host apply, account Save and worker acknowledgement.
fn generate(p: &mut Direct) {
    choose(p);
    send(p, "Change the heading to After");
    finish_generation(p);
    open_chat(p);
}

fn choose(p: &mut Direct) {
    choose_model(p, "ChatGPT · Fixture model");
}

#[test]
fn unconfigured_ai_shows_the_real_binding_error_without_inventing_a_connection() {
    let mut p = launch(false);
    let before = document(&mut p);
    // Choosing Add loads the account catalog; there is no check button.
    assert!(
        p.cloud.as_ref().unwrap().requests.iter().any(|request| request.url.ends_with("/ai/connections"))
    );
    let reply = p.cloud.as_mut().unwrap().api("GET", "/app/v1/ai/connections", Json::Null);
    assert_eq!(reply.status, 503);
    let body = json::parse_bytes(&reply.body).unwrap();
    let Some(Json::String(message)) = body.get("message") else { panic!("backend failure message") };
    press(&mut p, "Accounts");
    assert!(p.tree().nodes.values().any(|node| node.role == "alert" && node.name == *message));
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::None));
    send(&mut p, "Change the heading to After");
    assert!(!p.cloud.as_ref().unwrap().requests.iter().any(|request| request.url.ends_with("/ai/designs")));
    assert!(document(&mut p).same(&before));
}

#[test]
fn test_transport_checkpoint_crosses_catalog_binding_apply_account_save_and_one_undo() {
    let mut p = launch(true);
    let before = document(&mut p);
    generate(&mut p);
    let after = document(&mut p);
    assert!(!after.same(&before), "the verified checkpoint appears without a manual Apply");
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
    focus_document(&mut p);
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert!(document(&mut p).same(&before), "one undo restores the exact pre-job document");
}

#[test]
fn a_human_property_edit_prevents_the_authored_app_from_applying_an_old_checkpoint() {
    let mut p = queued_generation_for_polling();
    let mut cloud = p.cloud.take().unwrap();
    let poll = first_automatic_status(&mut p);
    let late = completed_status_response(&mut cloud, &poll);
    p.enter("content.text.value", "\"Human change\"");
    let human = document(&mut p);
    respond(&mut p, late);
    assert!(document(&mut p).same(&human));
    assert!(!cloud.requests.iter().any(|request| request.url.ends_with("/applied")));
    p.cloud = Some(cloud);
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
    let open = request(&send(&mut p, "Change the heading to After"), "/ai/editors");
    let start = request(&respond(&mut p, cloud.respond(&open)), "/ai/designs");
    let late = cloud.respond(&start);
    let close = request(&click(&mut p, "Stop"), "/close");
    respond(&mut p, cloud.respond(&close));
    respond(&mut p, late);
    assert_eq!(p.engine.state(ROOT, "aiLease"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiJob"), Some(Value::None));
    assert!(document(&mut p).same(&before));
    assert!(!p.tree().nodes.values().any(|node| node.role == "button" && node.name == "Apply proposal"));
    p.cloud = Some(cloud);
    generate(&mut p);
    press(&mut p, "New prompt");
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
    press(&mut p, "New prompt");
}

#[test]
fn leaving_the_editor_before_the_start_reply_closes_its_context() {
    let mut p = launch(true);
    choose(&mut p);
    let mut cloud = p.cloud.take().unwrap();
    let open = request(&send(&mut p, "Change the heading to After"), "/ai/editors");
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
    begin_failure: Mutex<Option<Failure>>,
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
                revoked: None,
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
        if let Some(failure) = self.control.begin_failure.lock().unwrap().clone() {
            return Err(failure);
        }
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
    choose_add(&mut p);
    (p, control)
}

#[test]
fn account_menu_shows_connected_provider_without_selecting_a_model() {
    let mut p = launch(true);
    let before = document(&mut p);
    press(&mut p, "Accounts");
    assert!(
        p.tree().nodes.values().any(|node| node.name == "ChatGPT connected: Fixture account"),
        "the actual connected account is visible before any model is selected"
    );
    assert!(find_control(&p, "button", "Sign in with ChatGPT").is_none());
    assert!(find_control(&p, "button", "Sign in with Claude").is_some());
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::None));
    assert!(!p.cloud.as_ref().unwrap().requests.iter().any(|r| r.url.ends_with("/ai/auth")));
    assert!(document(&mut p).same(&before));
}

#[test]
fn account_menu_failed_sign_in_has_a_visible_error_without_a_provider_message() {
    let (mut p, control) = launch_auth();
    let before = document(&mut p);
    *control.begin_failure.lock().unwrap() = Some(Failure::new(FailureKind::ResourceLimit));
    press(&mut p, "Accounts");
    let out = click(&mut p, "Sign in with Claude");
    assert!(
        p.tree().nodes.values().any(|node| {
            node.role == "alert" && node.name.contains("Sign-in could not start") && node.name.contains("413")
        }),
        "a structured HTTP error with no message still gives the user a visible explanation"
    );
    assert_eq!(p.engine.state(ROOT, "aiAuthenticating"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiLogin"), Some(Value::None));
    assert_eq!(p.cloud.as_ref().unwrap().requests.iter().filter(|r| r.url.ends_with("/ai/auth")).count(), 1);
    assert!(!out.requests.iter().any(|r| matches!(r, desen_frame::Request::OpenUrl { .. })));
    assert!(document(&mut p).same(&before));
}

#[test]
fn account_menu_disconnect_targets_its_account_without_a_model_selection() {
    let mut p = launch(true);
    let before = document(&mut p);
    press(&mut p, "Accounts");
    let disconnect = find_control(&p, "button", "Disconnect ChatGPT");
    assert!(disconnect.is_some(), "a connected account can be managed without choosing a model");
    p.press(disconnect.unwrap());
    let requests = &p.cloud.as_ref().unwrap().requests;
    assert!(requests.iter().any(|r| r.url.ends_with("/ai/connections/fixture-connection/disconnect")));
    assert!(!requests.iter().any(|r| r.url.ends_with("/ai/auth")));
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::None));
    assert!(document(&mut p).same(&before));
}

#[test]
fn subscription_login_opens_only_on_a_gesture_and_reloads_the_account_catalog() {
    let (mut p, control) = launch_auth();
    let before = document(&mut p);
    press(&mut p, "Accounts");
    let out = click(&mut p, "Sign in with ChatGPT");
    assert!(!out.requests.iter().any(|r| matches!(r, desen_frame::Request::OpenUrl { .. })));
    assert!(p.cloud.as_ref().unwrap().requests.iter().any(|r| r.url.ends_with("/ai/auth")));
    let out = click(&mut p, "Continue in browser");
    assert!(out.requests.iter().any(|r| matches!(r, desen_frame::Request::OpenUrl { url } if url == "https://auth.fixture.test/sign-in?state=fixture")));
    control.approved.store(true, std::sync::atomic::Ordering::Release);
    poll_login(&mut p);
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::None));
    let dropdown = model_dropdown(&p).expect("the connected account's models");
    p.press(dropdown);
    p.named_control("button", "ChatGPT · Fixture model");
    assert!(document(&mut p).same(&before));
}

#[test]
fn cancelling_after_the_provider_connected_reports_the_race_and_ignores_the_late_reply() {
    let (mut p, control) = launch_auth();
    let before = document(&mut p);
    press(&mut p, "Accounts");
    press(&mut p, "Sign in with Claude");
    assert!(!p.tree().nodes.values().any(|node| node.role == "button" && node.name == "Continue in browser"));
    let mut cloud = p.cloud.take().unwrap();
    // The editor checks the pending sign-in itself after its interval.
    p.t += 2100.0;
    let status = request(&p.tick(), "/status");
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
    let dropdown = model_dropdown(&p).expect("the reloaded account models");
    p.press(dropdown);
    p.named_control("button", "ChatGPT · Fixture model");
    assert!(document(&mut p).same(&before));
    p.cloud = Some(cloud);
}

#[test]
fn pending_login_cancellation_waits_for_the_backend_confirmation() {
    let (mut p, control) = launch_auth();
    press(&mut p, "Accounts");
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
    press(&mut p, "Accounts");
    press(&mut p, "Sign in with ChatGPT");
    control.approved.store(true, std::sync::atomic::Ordering::Release);
    poll_login(&mut p);
    generate(&mut p);
    let partial = document(&mut p);
    assert!(!partial.same(&before));
    press(&mut p, "Accounts");
    press(&mut p, "Disconnect ChatGPT");
    let requests = &p.cloud.as_ref().unwrap().requests;
    let close = requests.iter().rposition(|r| r.url.ends_with("/close")).unwrap();
    let disconnect = requests.iter().rposition(|r| r.url.ends_with("/disconnect")).unwrap();
    assert!(close < disconnect);
    assert_eq!(p.engine.state(ROOT, "aiLease"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiJob"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::None));
    assert!(!control.connected.load(std::sync::atomic::Ordering::Acquire));
    assert!(!p.tree().nodes.values().any(|node| node.role == "button" && node.name == "Apply proposal"));
    assert!(document(&mut p).same(&partial), "disconnect keeps the already saved result");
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
    assert!(delivered(&mut p));
    assert!(document(&mut p).same(&before), "inspecting usage keeps the delivered source");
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
    press(&mut p, "Accounts");
    press(&mut p, "Sign in with ChatGPT");
    control.approved.store(true, std::sync::atomic::Ordering::Release);
    poll_login(&mut p);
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
        "connected auth refreshes the catalog without another provider check"
    );
    let dropdown = model_dropdown(&p).expect("the model dropdown");
    p.press(dropdown);
    p.named_control("button", "ChatGPT · Fixture model");
    p.named_control("button", "Claude · Fixture Claude model");
    press(&mut p, "ChatGPT · Fixture model");
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::text("fixture-connection")));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::text("fixture-model")));
    choose_model(&mut p, "Claude · Fixture Claude model");
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::text("fixture-claude-connection")));
    assert_eq!(
        p.engine.state(ROOT, "aiModel"),
        Some(Value::text("fixture-claude-model")),
        "one pick chooses the provider's account and its model together"
    );
    assert!(document(&mut p).same(&before));
}

/// A queued real backend job, sent from the AI prompt.
fn queued_generation_for_polling() -> Direct {
    let mut p = launch(true);
    choose(&mut p);
    send(&mut p, "Change the heading to After");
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
    p.cloud = Some(cloud);
    respond(&mut p, replies);
    finish_generation(&mut p);
    assert!(delivered(&mut p), "a visual usage window does not interrupt real checkpoint delivery");
    assert!(p.engine.state(ROOT, "aiLease").unwrap().same(&lease));
    assert!(!document(&mut p).same(&before), "the verified result appears while the usage window is open");
    p.named_control("dialog", "Tokens & limits");
    press(&mut p, "Close usage");
    open_chat(&mut p);
    press(&mut p, "New prompt");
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
    p.cloud = Some(cloud);
    respond(&mut p, completed_reply);
    finish_generation(&mut p);
    assert!(delivered(&mut p));
    open_chat(&mut p);
    for _ in 0..3 {
        p.t += 2100.0;
        assert!(!has_status(&p.tick()), "the durable final ACK stops polling");
    }
    assert!(!document(&mut p).same(&before), "polling delivers the verified checkpoint");
    press(&mut p, "New prompt");
}

#[test]
fn closing_or_unmounting_an_active_poll_ignores_its_late_completion_and_stops_polling() {
    // Stop is the prompt's stop control; the sidebar AI toggle no longer exists.
    for leave in ["Stop", "Your projects"] {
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

// Plan section C: the AI design controls of the editor's toolbar. Each test
// fails on the earlier sidebar panel by an assertion, not a missing helper.

/// C1: choosing Add puts the AI prompt in the place of the toolbar buttons.
#[test]
fn choosing_add_replaces_the_toolbar_buttons_with_the_ai_prompt() {
    let mut p = launch(true);
    assert_eq!(p.engine.state(EDITOR_ROOT, "tool"), Some(Value::symbol("add")));
    for tool in ["add", "select", "delete"] {
        assert!(
            p.engine.find(&format!("{EDITOR_ROOT}/.stage/toolbar/.{tool}")).is_none(),
            "Add hides the toolbar's {tool} button"
        );
    }
    let prompt = find_control(&p, "textbox", PROMPT);
    assert!(prompt.is_some(), "the AI prompt takes the toolbar's place");
    let bar = find_control(&p, "toolbar", "AI design").expect("the prompt's toolbar");
    let identity = p.engine.identity(bar).unwrap();
    assert!(identity.starts_with(&format!("{EDITOR_ROOT}/.stage/")), "on the stage, not in the sidebar");
    let field = bounds(&p, prompt.unwrap());
    let toolbar = bounds(&p, bar);
    assert!(field.x >= toolbar.x && field.x + field.width <= toolbar.x + toolbar.width);
    assert!(f64::from(H) - (toolbar.y + toolbar.height) < 40.0, "at the bottom of the canvas: {toolbar:?}");
}

/// C2: Escape returns from the prompt to the Select tool and its buttons.
#[test]
fn escape_in_the_ai_prompt_returns_to_select() {
    let mut p = launch(true);
    if let Some(field) = find_control(&p, "textbox", PROMPT) {
        let (x, y) = p.center(field);
        p.click(x, y);
    }
    p.key_with("Escape", Modifiers::default());
    p.tick();
    assert_eq!(p.engine.state(EDITOR_ROOT, "tool"), Some(Value::symbol("select")), "Escape chooses Select");
    assert!(find_control(&p, "textbox", PROMPT).is_none(), "the prompt leaves with Add");
    let select = p.tree().node(&format!("{EDITOR_ROOT}/.stage/toolbar/.select"));
    assert_eq!(state(select, "pressed"), Some("true"), "the toolbar buttons come back");
}

/// C3: without a connected account, Accounts sits right of the prompt and
/// opens the connection popover above the toolbar.
#[test]
fn without_a_connection_ayarla_right_of_the_prompt_opens_the_connection_popover_above_the_toolbar() {
    let (mut p, _control) = launch_auth();
    let prompt = find_control(&p, "textbox", PROMPT);
    let setup = find_control(&p, "button", "Accounts");
    assert!(prompt.is_some() && setup.is_some(), "the prompt and Accounts");
    assert!(model_dropdown(&p).is_none(), "no model list without an account");
    let (field, button) = (bounds(&p, prompt.unwrap()), bounds(&p, setup.unwrap()));
    assert!(button.x >= field.x + field.width, "Accounts is right of the input");
    assert!(button.y < field.y + field.height && field.y < button.y + button.height, "on the same row");
    assert!(find_control(&p, "dialog", "AI accounts").is_none(), "the popover opens on a gesture");
    press(&mut p, "Accounts");
    let popover = find_control(&p, "dialog", "AI accounts").expect("the connection popover");
    p.named_control("button", "Sign in with ChatGPT");
    p.named_control("button", "Sign in with Claude");
    let bar = bounds(&p, find_control(&p, "toolbar", "AI design").expect("the prompt's toolbar"));
    let above = bounds(&p, popover);
    assert!(above.y + above.height <= bar.y, "above the toolbar: {above:?} {bar:?}");
    p.save("ai-toolbar-accounts");
}

/// C4: with an account, one dropdown immediately left of Accounts lists the
/// models of both providers; there is no separate account or model picker.
#[test]
fn with_accounts_one_dropdown_left_of_ayarla_lists_both_providers_models() {
    let (mut p, control) = launch_auth();
    let before = document(&mut p);
    let setup = find_control(&p, "button", "Accounts");
    assert!(setup.is_some(), "Accounts opens the accounts");
    p.press(setup.unwrap());
    press(&mut p, "Sign in with ChatGPT");
    control.approved.store(true, std::sync::atomic::Ordering::Release);
    poll_login(&mut p);
    let dropdown = model_dropdown(&p).expect("one model dropdown with an account");
    let (list, button) = (bounds(&p, dropdown), bounds(&p, find_control(&p, "button", "Accounts").unwrap()));
    let field = bounds(&p, find_control(&p, "textbox", PROMPT).unwrap());
    assert!(
        list.x >= field.x + field.width && list.x + list.width <= button.x,
        "between the input and Accounts"
    );
    assert!(button.x - (list.x + list.width) <= 8.0, "immediately left of Accounts");
    p.press(dropdown);
    p.named_control("button", "ChatGPT · Fixture model");
    p.named_control("button", "Claude · Fixture Claude model");
    let names = p.tree().nodes.values().map(|node| node.name.as_str()).collect::<Vec<_>>();
    assert!(!names.contains(&"ChatGPT · Fixture account") && !names.contains(&"Claude · Fixture account"));
    assert!(!names.iter().any(|name| name.starts_with("1. ") || name.starts_with("2. ")), "no step pickers");
    press(&mut p, "Claude · Fixture Claude model");
    assert_eq!(p.engine.state(ROOT, "aiConnection"), Some(Value::text("fixture-claude-connection")));
    assert_eq!(p.engine.state(ROOT, "aiModel"), Some(Value::text("fixture-claude-model")));
    assert_eq!(
        p.tree().node(&p.engine.identity(model_dropdown(&p).unwrap()).unwrap()).name,
        "Model: Fixture Claude model"
    );
    assert!(document(&mut p).same(&before));
}

/// C5: no provider readiness, provider check or connection check UI in any
/// AI surface, including during a pending sign-in.
#[test]
fn ai_surfaces_show_no_provider_or_connection_check_ui() {
    let (mut p, _control) = launch_auth();
    for opener in ["AI design", "Accounts", "Chat"] {
        if let Some(control) = find_control(&p, "button", opener) {
            p.press(control);
        }
    }
    if let Some(sign_in) = find_control(&p, "button", "Sign in with Claude") {
        p.press(sign_in);
    }
    let names = p.tree().nodes.values().map(|node| node.name.clone()).collect::<Vec<_>>();
    for check in ["Check providers", "Check connection", "Refresh status"] {
        assert!(!names.iter().any(|name| name == check), "no {check} control");
    }
    let ready = |name: &str| {
        name.split(|c: char| !c.is_alphanumeric()).any(|word| word.eq_ignore_ascii_case("ready"))
    };
    assert!(!names.iter().any(|name| ready(name.as_str())), "no readiness status: {names:?}");
}

/// C6: after sending, Stop shows on the right and the prompt stays enabled
/// while the work runs.
#[test]
fn sending_shows_durdur_on_the_right_and_keeps_the_prompt_enabled() {
    let mut p = launch(true);
    let prompt = find_control(&p, "textbox", PROMPT);
    assert!(prompt.is_some(), "the AI prompt");
    choose(&mut p);
    assert!(find_control(&p, "button", "Stop").is_none(), "nothing runs yet");
    let mut cloud = p.cloud.take().unwrap();
    let open = request(&send(&mut p, "Change the heading to After"), "/ai/editors");
    let start = request(&respond(&mut p, cloud.respond(&open)), "/ai/designs");
    respond(&mut p, cloud.respond(&start));
    let Some(Value::Record(job)) = p.engine.state(ROOT, "aiJob") else { panic!("a running job") };
    assert!(
        matches!(job.get("phase"), Some(phase) if *phase == Value::symbol("queued") || *phase == Value::symbol("running"))
    );
    let stop = find_control(&p, "button", "Stop").expect("Stop while the work runs");
    let field = find_control(&p, "textbox", PROMPT).expect("the prompt while the work runs");
    let (stop_box, field_box) = (bounds(&p, stop), bounds(&p, field));
    assert!(stop_box.x >= field_box.x + field_box.width, "Stop is right of the input");
    let bar = p.engine.identity(find_control(&p, "toolbar", "AI design").unwrap()).unwrap();
    for node in p
        .tree()
        .nodes
        .values()
        .filter(|node| node.role == "button" && node.id.starts_with(&format!("{bar}/")))
    {
        let other = bounds(&p, p.engine.find(&node.id).unwrap());
        assert!(other.x <= stop_box.x, "Stop is the rightmost control: {}", node.name);
    }
    let input = p.tree().node(&p.engine.identity(field).unwrap());
    assert_ne!(state(input, "disabled"), Some("true"), "the prompt stays enabled");
    assert_ne!(state(input, "readonly"), Some("true"), "the prompt stays writable");
    let (x, y) = p.center(field);
    p.click(x, y);
    assert_eq!(p.engine.focused(), Some(field), "the running prompt takes focus");
    let close = request(&click(&mut p, "Stop"), "/close");
    respond(&mut p, cloud.respond(&close));
    assert_eq!(p.engine.state(ROOT, "aiJob"), Some(Value::None));
    assert!(find_control(&p, "button", "Stop").is_none(), "Stop ends the work");
    p.cloud = Some(cloud);
}

/// C7: a separate text button opens the chat window, with the sent prompt
/// and the real progress, inside the App.
#[test]
fn a_separate_text_button_opens_the_chat_window_inside_the_app() {
    let mut p = launch(true);
    let chat = find_control(&p, "button", "Chat");
    assert!(chat.is_some(), "the chat's own text button");
    assert!(find_control(&p, "dialog", "AI chat").is_none(), "closed until asked");
    p.press(chat.unwrap());
    let window = find_control(&p, "dialog", "AI chat").expect("the chat window");
    let identity = p.engine.identity(window).unwrap();
    assert!(identity.starts_with(&format!("{EDITOR_ROOT}/")), "a window of the editor: {identity}");
    let b = bounds(&p, window);
    assert!(b.x >= 0.0 && b.y >= 0.0 && b.x + b.width <= f64::from(W) && b.y + b.height <= f64::from(H));
    generate(&mut p);
    let names = p.tree().nodes.values().map(|node| node.name.clone()).collect::<Vec<_>>();
    assert!(
        names.iter().any(|name| name == "user: Change the heading to After"),
        "the sent message: {names:?}"
    );
    assert!(names.iter().any(|name| name == "progress: Updating the heading"), "the real transport progress");
    assert!(names.iter().any(|name| name == "tool: apply: accepted"), "the real tool result");
    let next = p.engine.identity(p.named_control("button", "New prompt")).unwrap();
    assert!(next.starts_with(&format!("{identity}/")), "the completed job stays in the chat");
    p.save("ai-live-transcript");
    press(&mut p, "Close chat");
    assert!(find_control(&p, "dialog", "AI chat").is_none());
    assert_eq!(
        p.engine.state(ROOT, "aiJob").map(|job| job.same(&Value::None)),
        Some(false),
        "closing keeps the result"
    );
}

/// C8: the AI surfaces have no icons; every control is a written button.
#[test]
fn ai_controls_are_written_buttons_without_icons() {
    fn written_buttons(p: &Direct, surface: u64) -> usize {
        let surface = p.engine.identity(surface).unwrap().to_string();
        let nodes = p
            .tree()
            .nodes
            .values()
            .filter(|node| node.id.starts_with(&format!("{surface}/")))
            .cloned()
            .collect::<Vec<_>>();
        assert!(
            !nodes.iter().any(|node| node.role == "image" || node.role == "img"),
            "no icons in {surface}"
        );
        let buttons = nodes.iter().filter(|node| node.role == "button").collect::<Vec<_>>();
        for node in &buttons {
            assert!(!node.name.trim().is_empty(), "{} has a written name", node.id);
            let label = p.engine.find(&format!("{}/.label", node.id)).expect("a written label");
            let pixels = if state(node, "pressed") == Some("true") {
                let b = p.engine.bounds(label).unwrap();
                let (x0, y0) = (b.x.max(0.0) as u32, b.y.max(0.0) as u32);
                let (x1, y1) = (((b.x + b.width) as u32).min(W), ((b.y + b.height) as u32).min(H));
                (y0..y1)
                    .flat_map(|y| (x0..x1).map(move |x| (x, y)))
                    .filter(|&(x, y)| pixel(&p.pixels, x, y)[0] > 0xC0)
                    .count()
            } else {
                glyphs(p, label, &node.name)
            };
            assert!(pixels > 0, "{} draws its text", node.name);
        }
        buttons.len()
    }
    let (mut p, control) = launch_auth();
    let bar = find_control(&p, "toolbar", "AI design");
    assert!(bar.is_some(), "the AI prompt toolbar");
    press(&mut p, "Accounts");
    let popover = find_control(&p, "dialog", "AI accounts").expect("the connection popover");
    assert!(written_buttons(&p, popover) >= 2, "the sign-in buttons");
    press(&mut p, "Sign in with ChatGPT");
    control.approved.store(true, std::sync::atomic::Ordering::Release);
    poll_login(&mut p);
    p.press(model_dropdown(&p).unwrap());
    press(&mut p, "Chat");
    assert!(written_buttons(&p, bar.unwrap()) >= 5, "model, list, Accounts and Chat");
    let chat = find_control(&p, "dialog", "AI chat").expect("the chat window");
    assert!(written_buttons(&p, chat) >= 1, "Close chat");
}

fn focus_document(p: &mut Direct) {
    p.key_with("Escape", Modifiers::default());
    p.tick();
    let workspace = p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace")).unwrap();
    p.press(workspace);
    assert_eq!(p.engine.focused(), Some(workspace), "document Undo targets the workspace, not a text field");
}

fn job_number(p: &mut Direct, key: &str) -> f64 {
    let Some(Value::Record(job)) = p.engine.state(ROOT, "aiJob") else { panic!("an actual job") };
    let Some(Value::Number(value)) = job.get(key) else { panic!("numeric {key}: {job:?}") };
    *value
}

fn wait_for(p: &mut Direct, mut ready: impl FnMut(&mut Direct) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready(p) {
        assert!(Instant::now() < deadline, "the real fixture operation did not settle");
        std::thread::yield_now();
        p.t += 2100.0;
        p.tick();
    }
}

#[test]
fn a_second_job_starting_at_sequence_one_is_delivered_and_saved_again() {
    let mut p = launch(true);
    generate(&mut p);
    let first = p.engine.state(ROOT, "aiJob").unwrap();
    assert_eq!(job_number(&mut p, "acknowledged"), 1.0);
    send(&mut p, "Change the heading to Again");
    finish_generation(&mut p);
    let second = p.engine.state(ROOT, "aiJob").unwrap();
    assert!(!first.same(&second), "the second job has its own identity");
    assert_eq!(job_number(&mut p, "applied"), 1.0);
    assert_eq!(job_number(&mut p, "acknowledged"), 1.0);
    let written = desen_core::eval::package_map::written_value(&document(&mut p)).unwrap();
    let files = desen_core::syntax::lines::print_package(&written.package).unwrap().files;
    assert!(files.iter().any(|(path, text)| path == "pages/home.dsn" && text.contains("\"Again\"")));
    let applied = p.cloud.as_ref().unwrap().requests.iter().filter(|r| r.url.ends_with("/applied")).count();
    assert_eq!(applied, 2, "one real delivery per job, even when sequence numbers repeat");
}

#[test]
fn a_lost_applied_response_retries_the_same_body_without_applying_or_undoing_twice() {
    let mut p = queued_generation_for_polling();
    let before = document(&mut p);
    p.cloud.as_mut().unwrap().hold.push("/applied".into());
    let mut held = None;
    wait_for(&mut p, |p| {
        held = p.cloud.as_mut().unwrap().take_held_ending("/applied");
        held.is_some()
    });
    let applied = held.unwrap();
    let mut cloud = p.cloud.take().unwrap();
    let after = document(&mut p);
    assert!(!after.same(&before));
    let lost = cloud.respond(&applied);
    assert!(lost.iter().any(|r| matches!(r.part, desen_frame::ResponsePart::Head { status: 200, .. })));
    // The backend accepted the cursor, but that response was lost. Other
    // requests, including ordinary autosave, continue through the real host.
    p.cloud = Some(cloud);
    respond(
        &mut p,
        vec![desen_frame::Response {
            request: applied.id,
            part: desen_frame::ResponsePart::Error { reason: desen_frame::NetworkFailure::Network },
        }],
    );
    open_chat(&mut p);
    let retry = request(&click(&mut p, "Retry delivery"), "/applied");
    assert_eq!(retry.body, applied.body, "retry preserves the exact idempotent body");
    assert!(document(&mut p).same(&after), "retry does not run the source commands again");
    let mut cloud = p.cloud.take().unwrap();
    assert_eq!(cloud.take_held_ending("/applied").unwrap().id, retry.id);
    cloud.hold.retain(|suffix| suffix != "/applied");
    let replies = cloud.respond(&retry);
    p.cloud = Some(cloud);
    respond(&mut p, replies);
    finish_generation(&mut p);
    assert_eq!(job_number(&mut p, "acknowledged"), 1.0);
    press(&mut p, "Close chat");
    focus_document(&mut p);
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert!(document(&mut p).same(&before), "one Undo crosses the one delivered checkpoint");
}

type Gate = Arc<(Mutex<bool>, std::sync::Condvar)>;

struct PieceFactory {
    base: TestFactory,
    gate: Gate,
}

impl Factory for PieceFactory {
    fn providers(&self, account: &str) -> Result<Vec<ProviderStatus>, Failure> {
        self.base.providers(account)
    }
    fn connections(&self, account: &str) -> Result<Vec<Connection>, Failure> {
        self.base.connections(account)
    }
    fn transport(&self, account: &str, connection: &str) -> Result<Box<dyn Transport + Send>, Failure> {
        self.base.require_account(account)?;
        assert_eq!(connection, "fixture-connection");
        Ok(Box::new(PieceTransport {
            account: account.into(),
            revision: String::new(),
            step: 0,
            gate: self.gate.clone(),
        }))
    }
}

struct PieceTransport {
    account: String,
    revision: String,
    step: u8,
    gate: Gate,
}

impl Transport for PieceTransport {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure> {
        if account == self.account && connection == "fixture-connection" && model == "fixture-model" {
            Ok(Provider::ChatGpt)
        } else {
            Err(Failure::new(FailureKind::Permission))
        }
    }
    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        self.revision = generation.authoring_revision.into();
        Ok(())
    }
    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        let step = self.step;
        self.step += 1;
        if step == 0 {
            return Ok(Some(ProviderEvent::Progress("Building the first piece".into())));
        }
        if step == 2 {
            let (lock, signal) = &*self.gate;
            let (open, _) = signal
                .wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(5), |open| !*open)
                .unwrap();
            if !*open {
                return Err(Failure::new(FailureKind::Timeout));
            }
            return Ok(Some(ProviderEvent::Progress("Building the second piece".into())));
        }
        if step >= 4 {
            return Ok(Some(ProviderEvent::Completed));
        }
        let (id, value) = if step == 1 { ("first-piece", "First piece") } else { ("second-piece", "After") };
        Ok(Some(ProviderEvent::ToolCall {
            id: id.into(),
            request: object(vec![
                ("api", Json::Number(1.0)),
                ("method", text("apply")),
                ("expected_revision", text(&self.revision)),
                (
                    "commands",
                    Json::Array(vec![object(vec![
                        ("op", text("set")),
                        ("target", text(&format!("{LABEL}@content.text.value"))),
                        ("value", text(value)),
                    ])]),
                ),
            ]),
        }))
    }
    fn tool_result(&mut self, _id: &str, response: &Json) -> Result<(), Failure> {
        assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{response:?}");
        let Some(Json::String(revision)) = response.get("revision") else {
            panic!("the real Session revision")
        };
        self.revision.clone_from(revision);
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        *self.gate.0.lock().unwrap() = true;
        self.gate.1.notify_all();
        Ok(())
    }
}

#[test]
fn two_verified_pieces_appear_before_completion_and_share_one_undo_after_real_save_ack() {
    let app = archive();
    let owner = Arc::new(Mutex::new(None));
    let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let backend = Backend::new(
        Limits { jobs: 2, jobs_per_scope: 1, steps: 8, bytes: 128 * 1024 },
        EditorLimits { contexts: 2, contexts_per_session: 2, lease: Duration::from_secs(60) },
        Arc::new(PieceFactory { base: TestFactory(owner.clone()), gate: gate.clone() }),
    )
    .unwrap();
    let cloud = support::cloud::Cloud::with_ai_backend(backend);
    let Some(Json::String(account)) = cloud.account.get("id") else { panic!("real fixture account") };
    *owner.lock().unwrap() = Some(account.clone());
    let bindings = support::cloud::bindings(&app);
    let mut p = Direct::launch_blank_with_cloud(app, Vec::new(), environment(), bindings, Some(cloud));
    p.open_project(&project());
    p.select(LABEL);
    let before = document(&mut p);
    choose_add(&mut p);
    choose(&mut p);
    send(&mut p, "Build two pieces");
    wait_for(&mut p, |p| {
        job_number(p, "applied") == 1.0
            && p.engine.state(ROOT, "savedDocument").is_some_and(|saved| saved.same(&document(p)))
    });
    assert!(!completed(&mut p), "the first piece is visible and saved while the provider waits");
    assert_eq!(job_number(&mut p, "acknowledged"), 0.0, "a queued receipt is not a worker ACK");
    let first = document(&mut p);
    assert!(!first.same(&before));
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    finish_generation(&mut p);
    assert_eq!(job_number(&mut p, "acknowledged"), 2.0);
    assert_eq!(job_number(&mut p, "applied"), 2.0);
    let after = document(&mut p);
    assert!(!after.same(&first));
    focus_document(&mut p);
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert!(document(&mut p).same(&before), "one Undo restores the whole pre-job source");
    p.key_with("z", Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
    p.tick();
    assert!(document(&mut p).same(&after), "one Redo restores both verified pieces");
}
