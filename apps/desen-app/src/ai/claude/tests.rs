#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::thread;

use super::*;
use crate::ai::{EditorLease, Generation, Jobs, Limits, Phase, Scope, Start};

#[path = "readiness_tests.rs"]
mod readiness_tests;

#[path = "quota_tests.rs"]
mod quota_tests;

const OWNER: &str = "11111111111111111111111111111111";

/// A disk-commit checkpoint: blocking it must not retain metadata's mutex.
pub(super) struct CommitGate {
    staged: std::sync::mpsc::Sender<()>,
    release: Mutex<std::sync::mpsc::Receiver<()>>,
}
impl CommitGate {
    pub(super) fn after_persist(&self) {
        self.staged.send(()).unwrap();
        self.release.lock().unwrap().recv().unwrap();
    }
}

struct Fixture {
    root: PathBuf,
    adapter: ClaudeCode,
}

impl Fixture {
    fn new(mode: &str) -> Self {
        Self::with_limits(mode, limits())
    }

    fn with_limits(mode: &str, limits: ProcessLimits) -> Self {
        let root = std::env::temp_dir()
            .join(format!("desen-claude-test-{}", crate::storage::random_identifier().unwrap()));
        crate::storage::new_directory(&root).unwrap();
        let executable = root.join("claude-fixture");
        let source = SCRIPT.replace("@MODE@", mode);
        crate::storage::create_file(&executable, source.as_bytes()).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        let adapter =
            ClaudeCode::new(Config { executable, root: root.join("private"), owner: OWNER.into(), limits })
                .unwrap();
        Self { root, adapter }
    }

    fn login(&self) -> (AuthContext, Login) {
        let context = context("device-one");
        let login = self.adapter.begin_login(context.clone(), Provider::Claude).unwrap();
        assert_eq!(login.phase, LoginPhase::Pending);
        assert!(login.authorization_url.is_none());
        assert!(login.user_code.is_none());
        (context, login)
    }

    fn connected(&self) -> String {
        let (context, login) = self.login();
        let status = until(|| {
            let status = self.adapter.login_status(&context, &login.id).unwrap();
            (status.phase != LoginPhase::Pending).then_some(status)
        });
        assert_eq!(status.phase, LoginPhase::Connected, "{status:?}");
        status.connection.unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Ok(state) = self.adapter.0.state.lock() {
            for flow in state.flows.values() {
                flow.cancel.store(true, Ordering::Release);
            }
            for record in state.connections.values() {
                record.revoked.store(true, Ordering::Release);
            }
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while (self.adapter.0.processes.load(Ordering::Acquire) != 0
            || self.adapter.0.login_workers.load(Ordering::Acquire) != 0)
            && Instant::now() < deadline
        {
            thread::sleep(Duration::from_millis(5));
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn limits() -> ProcessLimits {
    ProcessLimits {
        processes: 4,
        login_flows: 4,
        connections: 4,
        frame_bytes: 1 << 20,
        output_bytes: 2 << 20,
        frames: 100,
        operation_timeout: Duration::from_secs(3),
        login_timeout: Duration::from_secs(4),
        generation_timeout: Duration::from_secs(5),
        poll_interval: Duration::from_millis(5),
    }
}

fn context(session: &str) -> AuthContext {
    AuthContext {
        account: OWNER.into(),
        session: session.into(),
        cancelled: Arc::new(AtomicBool::new(false)),
        deadline: Instant::now() + Duration::from_secs(30),
    }
}

fn until<T>(mut condition: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(value) = condition() {
            return value;
        }
        assert!(Instant::now() < deadline, "fixture did not reach its expected state");
        thread::sleep(Duration::from_millis(5));
    }
}

fn request(connection: &str) -> Start {
    Start {
        live: false,
        connection: connection.into(),
        model: "fixture-discovered-model".into(),
        prompt: "Change the label".into(),
        live_revision: "human-1".into(),
        files: object(vec![
            (
                "package.dsn",
                text(
                    "desen 1\n\npackage acme/claude-fixture\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
                ),
            ),
            (
                "pages/home.dsn",
                text(
                    "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  // Preserve the designer note.\n  content.text.value: \"Before\"\n",
                ),
            ),
        ]),
        page: Some("pages/home.dsn".into()),
        selection: Some("pages/home.dsn#home".into()),
        scope: desen_agent::context::scope(
            desen_core::authoring::ScopeMode::Selection,
            vec!["pages/home.dsn#home".into()],
        )
        .unwrap(),
    }
}

#[test]
fn official_login_is_private_owner_and_session_bound_and_catalog_is_discovered() {
    let fixture = Fixture::new("success");
    assert_eq!(fixture.adapter.providers("bob").unwrap_err().kind, FailureKind::Permission);
    let (context, login) = fixture.login();
    assert_eq!(
        fixture.adapter.login_status(&self::context("device-two"), &login.id).unwrap_err().kind,
        FailureKind::Missing
    );
    let status = until(|| {
        let status = fixture.adapter.login_status(&context, &login.id).unwrap();
        (status.phase != LoginPhase::Pending).then_some(status)
    });
    assert_eq!(status.phase, LoginPhase::Connected, "{status:?}");
    let id = status.connection.unwrap();
    assert!(identifier(&id));
    let connections = fixture.adapter.connections(OWNER).unwrap();
    assert_eq!(connections.len(), 1);
    assert_eq!(connections[0].id, id);
    assert_eq!(connections[0].label, "designer@example.test");
    assert_eq!(connections[0].models[0].id, "fixture-discovered-model");
    assert_eq!(connections[0].models[0].label, "Fixture discovered model");
    assert_eq!(
        fs::read_to_string(
            fixture.adapter.0.config.root.join("profiles").join(&id).join("config/environment-proof")
        )
        .unwrap(),
        "private"
    );
    let second = ClaudeCode::new(Config {
        executable: fixture.adapter.0.config.executable.clone(),
        root: fixture.adapter.0.config.root.clone(),
        owner: OWNER.into(),
        limits: limits(),
    });
    assert_eq!(second.err().unwrap().kind, FailureKind::Unavailable);
    assert_eq!(
        fixture.adapter.cancel_login(&context, &login.id).unwrap_err().kind,
        FailureKind::InvalidState
    );
    assert!(!fixture.adapter.disconnect(OWNER, &id).unwrap().remote_confirmed);
    assert!(fixture.adapter.connections(OWNER).unwrap().is_empty());
    assert_eq!(fixture.adapter.transport(OWNER, &id).err().unwrap().kind, FailureKind::Missing);
}

#[test]
fn cancelled_or_expired_logins_never_publish_a_late_connection() {
    for expired in [false, true] {
        let fixture = Fixture::new("login-block");
        let (context, login) = fixture.login();
        if expired {
            context.cancelled.store(true, Ordering::Release);
        } else {
            fixture.adapter.cancel_login(&context, &login.id).unwrap();
        }
        until(|| (fixture.adapter.0.processes.load(Ordering::Acquire) == 0).then_some(()));
        assert!(fixture.adapter.0.state.lock().unwrap().connections.is_empty());
        assert!(fixture.adapter.connections(OWNER).unwrap().is_empty());
        if !expired {
            assert_eq!(
                fixture.adapter.login_status(&context, &login.id).unwrap().phase,
                LoginPhase::Cancelled
            );
        }
    }
}

#[test]
fn another_device_cannot_prune_an_unobserved_terminal_login() {
    let fixture = Fixture::new("success");
    let (context, login) = fixture.login();
    until(|| {
        let state = fixture.adapter.0.state.lock().unwrap();
        let flow = state.flows.get(&login.id).unwrap();
        (flow.status.phase == LoginPhase::Connected && !flow.busy).then_some(())
    });
    let _other = fixture.adapter.begin_login(self::context("device-two"), Provider::Claude).unwrap();
    let observed = fixture.adapter.login_status(&context, &login.id).unwrap();
    assert_eq!(observed.phase, LoginPhase::Connected);
    assert!(observed.connection.is_some());
}

#[test]
fn dropping_the_adapter_cancels_and_cleans_its_pending_private_login() {
    let fixture = Fixture::new("login-block");
    let adapter = ClaudeCode::new(Config {
        executable: fixture.adapter.0.config.executable.clone(),
        root: fixture.root.join("drop-private"),
        owner: OWNER.into(),
        limits: limits(),
    })
    .unwrap();
    let inner = adapter.0.clone();
    adapter.begin_login(context("drop-device"), Provider::Claude).unwrap();
    until(|| {
        fs::read_dir(inner.config.root.join("profiles"))
            .unwrap()
            .flatten()
            .any(|entry| entry.path().join("config/login-started").exists())
            .then_some(())
    });
    drop(adapter);
    assert_eq!(inner.login_workers.load(Ordering::Acquire), 0);
    assert_eq!(inner.processes.load(Ordering::Acquire), 0);
    assert_eq!(fs::read_dir(inner.config.root.join("profiles")).unwrap().count(), 0);
}

#[test]
fn a_login_expiring_while_commit_waits_cannot_publish_a_connection() {
    let fixture = Fixture::new("commit-gate");
    let (context, login) = fixture.login();
    let profile = until(|| {
        fs::read_dir(fixture.adapter.0.config.root.join("profiles"))
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .find(|path| path.join("config/initialize-pending").exists())
    });
    let mut state = fixture.adapter.0.state.lock().unwrap();
    state.flows.get_mut(&login.id).unwrap().deadline = Instant::now() - Duration::from_millis(1);
    fs::write(profile.join("config/release-initialize"), b"").unwrap();
    until(|| profile.join("config/initialize-sent").exists().then_some(()));
    drop(state);
    until(|| {
        let state = fixture.adapter.0.state.lock().unwrap();
        let flow = state.flows.get(&login.id).unwrap();
        (!flow.busy).then_some(())
    });
    assert_eq!(fixture.adapter.login_status(&context, &login.id).unwrap().phase, LoginPhase::Cancelled);
    assert!(fixture.adapter.connections(OWNER).unwrap().is_empty());
}

#[test]
fn reauthorization_releases_the_previous_process_under_a_single_slot_policy() {
    let mut policy = limits();
    policy.processes = 1;
    let fixture = Fixture::with_limits("success", policy);
    let connection = fixture.connected();
    let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
    for _ in 0..2 {
        assert_eq!(
            transport.authorize(OWNER, &connection, "fixture-discovered-model").unwrap(),
            Provider::Claude
        );
        assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 1);
    }
    transport.cancel().unwrap();
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
}

#[test]
fn status_and_cancel_remain_available_during_a_staged_durable_commit() {
    let fixture = Fixture::new("success");
    let (staged_tx, staged_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    *fixture.adapter.0.commit_gate.lock().unwrap() =
        Some(Arc::new(CommitGate { staged: staged_tx, release: Mutex::new(release_rx) }));
    let (context, login) = fixture.login();
    staged_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let connection = fs::read_dir(fixture.adapter.0.config.root.join("connections"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .file_name()
        .into_string()
        .unwrap()
        .trim_end_matches(".json")
        .to_string();
    assert!(connection_path(&fixture.adapter.0.config.root, &connection).exists());
    let adapter = fixture.adapter.clone();
    let id = login.id.clone();
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    let worker = thread::spawn(move || {
        let status = adapter.login_status(&context, &id);
        let cancel = adapter.cancel_login(&context, &id);
        reply_tx.send((status, cancel)).unwrap();
    });
    let before_release = reply_rx.recv_timeout(Duration::from_secs(1));
    let durable_cancel = revoked(&fixture.adapter.0.config.root, &connection).unwrap();
    // Reopen only the nonsecret metadata snapshot at the crash boundary. A
    // cancelled durable enrollment cannot become usable after a restart.
    let recovery = fixture.root.join("recovery");
    crate::storage::new_directory(&recovery).unwrap();
    for name in ["connections", "revoked", "profiles"] {
        crate::storage::new_directory(&recovery.join(name)).unwrap();
    }
    crate::storage::create_file(&recovery.join("owner"), OWNER.as_bytes()).unwrap();
    crate::storage::create_file(
        &connection_path(&recovery, &connection),
        &crate::storage::read(&connection_path(&fixture.adapter.0.config.root, &connection), 4096).unwrap(),
    )
    .unwrap();
    if durable_cancel {
        crate::storage::create_file(&recovery.join("revoked").join(&connection), b"").unwrap();
    }
    // Release before asserting so a regression cannot strand the fixture.
    release_tx.send(()).unwrap();
    worker.join().unwrap();
    let (status, cancel) = before_release.expect("status/cancel waited for the staged disk commit");
    assert_eq!(status.unwrap().phase, LoginPhase::Pending);
    cancel.unwrap();
    assert!(durable_cancel);
    let recovered = ClaudeCode::new(Config {
        executable: fixture.adapter.0.config.executable.clone(),
        root: recovery,
        owner: OWNER.into(),
        limits: limits(),
    })
    .unwrap();
    assert!(recovered.connections(OWNER).unwrap().is_empty());
    until(|| (fixture.adapter.0.login_workers.load(Ordering::Acquire) == 0).then_some(()));
    assert!(fixture.adapter.connections(OWNER).unwrap().is_empty());
    assert!(!connection_path(&fixture.adapter.0.config.root, &connection).exists());
    assert_eq!(fs::read_dir(fixture.adapter.0.config.root.join("revoked")).unwrap().count(), 0);
}

#[test]
fn api_billing_or_missing_real_catalog_never_becomes_a_subscription_connection() {
    for mode in ["api-key", "managed-key", "third-party", "sdk-billing", "missing-models", "duplicate-models"]
    {
        let fixture = Fixture::new(mode);
        let (context, login) = fixture.login();
        let status = until(|| {
            let status = fixture.adapter.login_status(&context, &login.id).unwrap();
            (status.phase != LoginPhase::Pending).then_some(status)
        });
        assert_eq!(status.phase, LoginPhase::Failed, "{mode}: {status:?}");
        assert!(status.connection.is_none());
        assert!(fixture.adapter.connections(OWNER).unwrap().is_empty());
    }
}

#[test]
fn sdk_system_prompt_is_separate_from_the_designers_private_context() {
    let fixture = Fixture::new("prompt-boundary");
    let connection = fixture.connected();
    let proof = fixture.adapter.0.config.root.join("profiles").join(&connection).join("config");
    let arguments = |name: &str| {
        let bytes = fs::read(proof.join(name)).unwrap();
        assert_eq!(bytes.last(), Some(&0));
        bytes[..bytes.len() - 1]
            .split(|byte| *byte == 0)
            .map(|argument| String::from_utf8(argument.to_vec()).unwrap())
            .collect::<Vec<_>>()
    };
    let system_prompt = |arguments: &[String]| {
        arguments
            .windows(2)
            .find_map(|pair| (pair[0] == "--system-prompt").then(|| pair[1].clone()))
            .expect("The SDK process needs an explicit system prompt, including catalog discovery.")
    };
    assert_eq!(system_prompt(&arguments("catalog-arguments")), "");

    let mut start = request(&connection);
    start.prompt = "private-designer-prompt-marker".into();
    let page =
        string(&start.files, "pages/home.dsn").unwrap().replace("Before", "private-designer-source-marker");
    let Json::Object(files) = &mut start.files else { panic!("fixture package files") };
    files.iter_mut().find(|(path, _)| path == "pages/home.dsn").unwrap().1 = text(&page);
    let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
    let jobs = Jobs::new(Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap();
    let scope = Scope::authenticated(OWNER, "editor").unwrap();
    let queued = jobs.start(&scope, start, &mut *transport).unwrap();
    let status = jobs.run(&scope, &queued.id, "human-1", &mut *transport).unwrap();
    assert_eq!(status.phase, Phase::Completed, "{status:?}");
    let proposal = status.proposal.unwrap();
    assert!(string(proposal.preview.get("files").unwrap(), "pages/home.dsn").unwrap().contains("\"After\""));

    let arguments = arguments("model-arguments");
    let system = system_prompt(&arguments);
    assert!(system.contains("# Desen yazarlık API sözleşmesi"));
    assert!(system.contains("### 6.1 Belge identity'leri"));
    assert!(system.contains("### 8.3 Komutlar"));
    assert!(system.contains("Accepted changes must be applied inside this PRIVATE authoring Session"));
    for argument in &arguments {
        assert!(!argument.contains("private-designer-prompt-marker"));
        assert!(!argument.contains("private-designer-source-marker"));
        assert!(!argument.contains("\"authoring_revision\""));
    }
    let user = json::parse_bytes(&fs::read(proof.join("user-request")).unwrap()).unwrap();
    assert_eq!(user.get("type"), Some(&text("user")));
    let content = string(user.get("message").unwrap(), "content").unwrap();
    let context = json::parse(content).expect("Only designer JSON belongs in the user message.");
    assert_eq!(context.get("prompt"), Some(&text("private-designer-prompt-marker")));
    assert_eq!(context.get("authoring_revision"), Some(&text("2")));
    let snapshot = context.get("snapshot").unwrap();
    assert_eq!(snapshot.get("page"), Some(&text("pages/home.dsn")));
    assert!(
        string(snapshot.get("files").unwrap(), "pages/home.dsn")
            .unwrap()
            .contains("private-designer-source-marker")
    );
    assert!(!content.contains("# Desen yazarlık API sözleşmesi"));
}

#[test]
fn sdk_mcp_tools_use_the_workers_existing_authoring_session() {
    let fixture = Fixture::new("success");
    let connection = fixture.connected();
    let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
    let jobs = Jobs::new(Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap();
    let scope = Scope::authenticated(OWNER, "editor").unwrap();
    let queued = jobs.start(&scope, request(&connection), &mut *transport).unwrap();
    let status = jobs.run(&scope, &queued.id, "human-1", &mut *transport).unwrap();
    assert_eq!(status.phase, Phase::Completed, "{status:?}");
    let proposal = status.proposal.unwrap();
    let page = string(proposal.preview.get("files").unwrap(), "pages/home.dsn").unwrap();
    assert!(page.contains("\"After\""));
    assert!(page.contains("// Preserve the designer note."));
    assert_ne!(proposal.commands, Json::Array(vec![]));
    let returned = fs::read_to_string(
        fixture.adapter.0.config.root.join("profiles").join(connection).join("config/tool-response"),
    )
    .unwrap();
    assert!(returned.contains("structuredContent"));
    assert!(returned.contains("\\\"After\\\""));
}

/// The `result` of the MCP reply a fixture recorded in `name`.
fn mcp_result(fixture: &Fixture, connection: &str, name: &str) -> Json {
    let path = fixture.adapter.0.config.root.join("profiles").join(connection).join("config").join(name);
    let reply = json::parse_bytes(&fs::read(&path).unwrap()).unwrap();
    let rpc = reply
        .get("response")
        .and_then(|response| response.get("response"))
        .and_then(|response| response.get("mcp_response"))
        .unwrap_or_else(|| panic!("{name}: {}", reply.to_text()));
    rpc.get("result").cloned().unwrap_or_else(|| panic!("{name}: {}", rpc.to_text()))
}

#[test]
fn sdk_mcp_refuses_the_models_own_open_and_accepts_an_in_scope_edit_in_the_same_session() {
    // Plan F over the real SDK MCP path: the job's selection reaches Start
    // through its existing page/selection. The host opened the session
    // before the model's turn, so an `open` with the `existing` scope and
    // one without a scope are refused by core's own general refusal, and
    // the edit inside the selection is accepted by that same session.
    let fixture = Fixture::new("scope-open");
    let connection = fixture.connected();
    let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
    let jobs = Jobs::new(Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap();
    let scope = Scope::authenticated(OWNER, "editor").unwrap();
    let queued = jobs.start(&scope, request(&connection), &mut *transport).unwrap();
    let status = jobs.run(&scope, &queued.id, "human-1", &mut *transport).unwrap();
    for name in ["open-existing-response", "open-unscoped-response"] {
        let result = mcp_result(&fixture, &connection, name);
        assert_eq!(result.get("isError"), Some(&Json::Bool(true)), "{name}: {}", result.to_text());
        let content = result.get("structuredContent").unwrap();
        assert_eq!(content.get("ok"), Some(&Json::Bool(false)), "{name}");
        let code = string(content.get("error").unwrap(), "code").unwrap();
        assert!(matches!(code, "method-not-offered" | "scope-locked"), "{name}: {code}");
    }
    let edit = mcp_result(&fixture, &connection, "tool-response");
    assert_eq!(edit.get("isError"), Some(&Json::Bool(false)), "{}", edit.to_text());
    assert_eq!(edit.get("structuredContent").unwrap().get("ok"), Some(&Json::Bool(true)));
    assert_eq!(status.phase, Phase::Completed, "{status:?}");
    let proposal = status.proposal.unwrap();
    assert!(string(proposal.preview.get("files").unwrap(), "pages/home.dsn").unwrap().contains("\"After\""));
}

#[test]
fn sdk_tool_instructions_and_system_prompt_are_the_shared_agent_pipelines() {
    let fixture = Fixture::new("prompt-boundary");
    let connection = fixture.connected();
    let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
    let jobs = Jobs::new(Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap();
    let scope = Scope::authenticated(OWNER, "editor").unwrap();
    let queued = jobs.start(&scope, request(&connection), &mut *transport).unwrap();
    jobs.run(&scope, &queued.id, "human-1", &mut *transport).unwrap();

    // The shared policy's own sentences, not an App copy of them.
    let policy = [
        "Read before you edit: call capabilities, then outline",
        "Never collect literal properties into structure.spread",
        "Every add, create and rename gives a meaningful English name",
    ];
    let retired =
        "Group compatible literal property assignments on a newly authored thing in structure.spread";

    let initialized = mcp_result(&fixture, &connection, "mcp-initialize");
    let instructions = string(&initialized, "instructions").unwrap();
    for sentence in policy {
        assert!(instructions.contains(sentence), "MCP instructions lack: {sentence}");
    }
    assert!(instructions.contains("Mode `selection` (the selected area)"));
    assert!(!instructions.contains(retired));

    let listed = mcp_result(&fixture, &connection, "tool-schema");
    let Some(Json::Array(tools)) = listed.get("tools") else { panic!("{}", listed.to_text()) };
    assert_eq!(tools.len(), 1);
    let tool = &tools[0];
    assert_eq!(string(tool, "name").unwrap(), "desen_authoring");
    let description = string(tool, "description").unwrap();
    for sentence in policy {
        assert!(description.contains(sentence), "tool description lacks: {sentence}");
    }
    assert!(!description.contains(retired));
    let request = tool
        .get("inputSchema")
        .and_then(|schema| schema.get("properties"))
        .and_then(|properties| properties.get("request"))
        .and_then(|request| request.get("properties"))
        .unwrap();
    let Some(Json::Array(methods)) = request.get("method").and_then(|method| method.get("enum")) else {
        panic!("{}", request.to_text())
    };
    for offered in ["capabilities", "outline", "review", "changes", "apply"] {
        assert!(methods.contains(&text(offered)), "{offered} is not offered");
    }
    assert!(!methods.contains(&text("open")), "the host opened the session; open is not offered");
    // The named kinds' rule is the shared descriptor's schema.
    let command = request.get("commands").and_then(|commands| commands.get("items")).unwrap();
    assert!(matches!(command.get("allOf"), Some(Json::Array(rules)) if !rules.is_empty()));

    let proof = fixture.adapter.0.config.root.join("profiles").join(&connection).join("config");
    let bytes = fs::read(proof.join("model-arguments")).unwrap();
    let arguments: Vec<String> = bytes[..bytes.len() - 1]
        .split(|byte| *byte == 0)
        .map(|argument| String::from_utf8(argument.to_vec()).unwrap())
        .collect();
    let system = arguments
        .windows(2)
        .find_map(|pair| (pair[0] == "--system-prompt").then(|| pair[1].clone()))
        .unwrap();
    for sentence in policy {
        assert!(system.contains(sentence), "system prompt lacks: {sentence}");
    }
    assert!(!system.contains(retired));
}

#[test]
fn http_selection_reaches_the_real_mcp_session_and_model_context() {
    let fixture = Fixture::new("scope-http");
    let connection = fixture.connected();
    let backend = crate::ai::http::Backend::new(
        Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 },
        crate::ai::http::EditorLimits {
            contexts: 2,
            contexts_per_session: 2,
            lease: Duration::from_secs(30),
        },
        Arc::new(fixture.adapter.clone()),
    )
    .unwrap();
    let cancelled = Arc::new(AtomicBool::new(false));
    let deadline = Instant::now() + Duration::from_secs(30);
    let invoke = |path: &str, input: Option<Json>| {
        let request = crate::http::Request {
            method: "POST".into(),
            target: path.into(),
            headers: std::collections::BTreeMap::new(),
            body: input.map_or_else(Vec::new, |value| value.to_text().into_bytes()),
            peer: None,
        };
        backend
            .handle(OWNER, "device-one", cancelled.clone(), deadline, &request, path)
            .unwrap_or_else(|reply| reply)
    };
    let editor = invoke("/ai/editors", None);
    assert_eq!(editor.status, 201);
    let editor = json::parse_bytes(&editor.body).unwrap();
    let editor = string(&editor, "id").unwrap();
    let baseline = request(&connection);
    let mut files = baseline.files;
    if let Json::Object(entries) = &mut files {
        let (_, page) = entries.iter_mut().find(|(name, _)| name == "pages/home.dsn").unwrap();
        *page = text(
            "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  thing label\n    content.text.value: \"Before\"\n",
        );
    }
    let root = "pages/home.dsn#home/label";
    let started = invoke(
        "/ai/designs",
        Some(object(vec![
            ("editor", text(editor)),
            ("connection", text(&connection)),
            ("model", text("fixture-discovered-model")),
            ("prompt", text("Change only the selected label")),
            ("revision", text("human-1")),
            ("files", files),
            ("page", text("pages/home.dsn")),
            ("selection", text(root)),
            ("mode", text("selection")),
            ("roots", Json::Array(vec![text(root)])),
        ])),
    );
    assert_eq!(started.status, 201, "{}", String::from_utf8_lossy(&started.body));
    let started = json::parse_bytes(&started.body).unwrap();
    let id = string(&started, "id").unwrap();
    let status = until(|| {
        let reply = invoke(
            &format!("/ai/designs/{id}/status"),
            Some(object(vec![("editor", text(editor)), ("revision", text("human-1"))])),
        );
        assert_eq!(reply.status, 200);
        let status = json::parse_bytes(&reply.body).unwrap();
        (!matches!(status.get("phase"), Some(Json::String(phase)) if phase == "queued" || phase == "running"))
            .then_some(status)
    });
    for name in ["open-existing-response", "open-unscoped-response"] {
        let result = mcp_result(&fixture, &connection, name);
        assert_eq!(result.get("isError"), Some(&Json::Bool(true)), "{name}: {result:?}");
        let code = result.get("structuredContent").unwrap().get("error").unwrap().get("code");
        assert!(
            matches!(code, Some(Json::String(code)) if code == "method-not-offered" || code == "scope-locked")
        );
    }
    let outside = mcp_result(&fixture, &connection, "outside-response");
    assert_eq!(outside.get("isError"), Some(&Json::Bool(true)));
    assert_eq!(
        outside.get("structuredContent").unwrap().get("error").unwrap().get("code"),
        Some(&text("out-of-scope"))
    );
    assert_eq!(mcp_result(&fixture, &connection, "tool-response").get("isError"), Some(&Json::Bool(false)));
    assert_eq!(status.get("phase"), Some(&text("completed")), "{status:?}");
    let page = status.get("proposal").unwrap().get("preview").unwrap().get("files").unwrap();
    let page = string(page, "pages/home.dsn").unwrap();
    assert!(page.contains("\"After\""));
    assert!(!page.contains("layout.flow"));
    let proof = fixture.adapter.0.config.root.join("profiles").join(&connection).join("config/user-request");
    let user = json::parse_bytes(&fs::read(proof).unwrap()).unwrap();
    let context = json::parse(string(user.get("message").unwrap(), "content").unwrap()).unwrap();
    let work = string(&context, "work").unwrap();
    assert!(work.contains("Desen work in mode `selection`."));
    assert!(work.contains(root));
    assert!(work.contains("the session enforces it"));
    assert_eq!(
        invoke(&format!("/ai/designs/{id}/release"), Some(object(vec![("editor", text(editor))]))).status,
        204
    );
    assert_eq!(invoke(&format!("/ai/editors/{editor}/close"), None).status, 204);
}

#[test]
fn sdk_assistant_errors_are_failures_without_exposing_error_text_as_progress() {
    for (code, kind, retained) in [
        ("authentication_failed", FailureKind::Reauthentication, true),
        ("billing_error", FailureKind::ProviderFailure, true),
        ("rate_limit", FailureKind::Quota, true),
        ("invalid_request", FailureKind::InvalidRequest, true),
        ("server_error", FailureKind::ProviderFailure, true),
        ("unknown", FailureKind::ProviderFailure, true),
        ("unknown-fixture-token-secret", FailureKind::ProviderFailure, false),
    ] {
        let fixture = Fixture::new(&format!("assistant-error-{code}"));
        let connection = fixture.connected();
        let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
        let jobs = Jobs::new(Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap();
        let scope = Scope::authenticated(OWNER, "editor").unwrap();
        let queued = jobs.start(&scope, request(&connection), &mut *transport).unwrap();
        let status = jobs.run(&scope, &queued.id, "human-1", &mut *transport).unwrap();
        assert_eq!(status.phase, Phase::Failed, "{code}: {status:?}");
        assert!(status.proposal.is_none());
        assert!(status.progress.is_none(), "{code}: error content became model progress");
        let failure = status.failure.unwrap();
        assert_eq!(failure.kind, kind, "{code}");
        assert_eq!(failure.provider_code.as_deref(), retained.then_some(code));
        assert_eq!(failure.http_status, None);
        assert_eq!(failure.request_id, None);
        assert!(!format!("{failure:?}").contains("fixture-token-secret"));
    }
}

#[test]
fn eof_or_unsafe_nested_ids_never_complete_or_apply_a_proposal() {
    for mode in ["eof", "unsafe-id"] {
        let fixture = Fixture::new(mode);
        let connection = fixture.connected();
        let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
        let jobs = Jobs::new(Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap();
        let scope = Scope::authenticated(OWNER, "editor").unwrap();
        let queued = jobs.start(&scope, request(&connection), &mut *transport).unwrap();
        let status = jobs.run(&scope, &queued.id, "human-1", &mut *transport).unwrap();
        assert_eq!(status.phase, Phase::Failed, "{mode}: {status:?}");
        assert!(status.proposal.is_none());
        assert_eq!(status.failure.unwrap().kind, FailureKind::InterruptedStream);
    }
}

#[test]
fn a_large_process_input_keeps_draining_stdout_and_preserves_every_frame() {
    const BURST_FRAMES: usize = 256;
    let mut policy = limits();
    policy.frames = BURST_FRAMES + 2;
    let fixture = Fixture::with_limits("duplex-burst", policy);
    let profile = process::prepare_profile(&fixture.adapter.0.config.root, "duplex-fixture").unwrap();
    let stop = Stop {
        flags: vec![],
        deadline: Instant::now() + policy.operation_timeout,
        auth_deadline: None,
        cancelled: None,
        lease: None,
    };
    let mut process = Process::spawn(&fixture.adapter.0, &profile, &[], stop, true).unwrap();
    process.send(&object(vec![("start", Json::Bool(true))])).unwrap();
    assert_eq!(process.frame().unwrap().as_deref(), Some("{\"ready\":true}"));

    // Both directions exceed the child's pipe capacity. The child must
    // finish its output burst before it can read this complete input line.
    let input =
        object(vec![("request_id", text("large-response")), ("payload", text(&"x".repeat(512 * 1024)))]);
    let input_bytes = u32::try_from(input.to_text().len()).unwrap();
    process.send(&input).unwrap();
    let padding = "b".repeat(2048);
    for sequence in 0..BURST_FRAMES {
        let frame = json::parse(&process.frame().unwrap().unwrap()).unwrap();
        assert_eq!(frame.get("sequence"), Some(&Json::Number(f64::from(u32::try_from(sequence).unwrap()))));
        assert_eq!(frame.get("padding"), Some(&text(&padding)));
    }
    let accepted = json::parse(&process.frame().unwrap().unwrap()).unwrap();
    assert_eq!(accepted, object(vec![("accepted-bytes", Json::Number(f64::from(input_bytes)))]));
    assert!(process.frame().unwrap().is_none(), "the child must reach clean EOF after its acknowledgement");
    assert!(process.wait().unwrap().success());
    drop(process);
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
}

#[test]
fn blocked_provider_io_stops_on_cancel_and_releases_the_process_slot() {
    let fixture = Fixture::new("generation-block");
    let connection = fixture.connected();
    let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
    let jobs = Jobs::new(Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap();
    let scope = Scope::authenticated(OWNER, "editor").unwrap();
    let queued = jobs.start(&scope, request(&connection), &mut *transport).unwrap();
    let running_jobs = jobs.clone();
    let running_scope = scope.clone();
    let id = queued.id.clone();
    let worker = thread::spawn(move || running_jobs.run(&running_scope, &id, "human-1", &mut *transport));
    let marker =
        fixture.adapter.0.config.root.join("profiles").join(&connection).join("config/generation-started");
    until(|| marker.exists().then_some(()));
    assert!(fixture.adapter.0.processes.load(Ordering::Acquire) > 0);
    assert_eq!(jobs.cancel(&scope, &queued.id).unwrap().phase, Phase::Cancelled);
    assert_eq!(worker.join().unwrap().unwrap().phase, Phase::Cancelled);
    until(|| (fixture.adapter.0.processes.load(Ordering::Acquire) == 0).then_some(()));
    assert!(jobs.status(&scope, &queued.id, "human-1").unwrap().proposal.is_none());
}

#[test]
fn a_generation_deadline_fails_as_timeout_without_revoking_the_connected_account() {
    let mut policy = limits();
    policy.generation_timeout = Duration::from_millis(250);
    let fixture = Fixture::with_limits("generation-block", policy);
    let connection = fixture.connected();
    let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
    let jobs = Jobs::new(Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap();
    let scope = Scope::authenticated(OWNER, "editor").unwrap();
    let queued = jobs.start(&scope, request(&connection), &mut *transport).unwrap();
    let status = jobs.run(&scope, &queued.id, "human-1", &mut *transport).unwrap();
    assert_eq!(status.phase, Phase::Failed);
    assert!(status.proposal.is_none());
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
    let failure = status.failure.unwrap();
    assert_eq!(format!("{:?}", failure.kind), "Timeout");
    assert_eq!(failure.http_status, None, "a local deadline is not a provider HTTP response");
    assert_eq!(failure.provider_code, None);
    assert_eq!(failure.request_id, None);
    let catalog = fixture.adapter.connections(OWNER).unwrap();
    assert_eq!(catalog.len(), 1);
    assert_eq!(catalog[0].id, connection, "timing out one generation does not revoke its account");
}

#[test]
fn a_catalog_operation_deadline_is_timeout_and_releases_the_private_process() {
    let mut policy = limits();
    policy.operation_timeout = Duration::from_millis(250);
    let fixture = Fixture::with_limits("status-block", policy);
    let connection = fixture.connected();
    // Consume the one-use login handoff before blocking a fresh discovery.
    assert_eq!(fixture.adapter.connections(OWNER).unwrap().len(), 1);
    let block = fixture.adapter.0.config.root.join("profiles").join(&connection).join("config/block-status");
    fs::write(&block, b"").unwrap();
    let failure = fixture.adapter.connections(OWNER).unwrap_err();
    fs::remove_file(block).unwrap();
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
    assert_eq!(format!("{:?}", failure.kind), "Timeout");
    assert_eq!(failure.http_status, None);
    assert_eq!(fixture.adapter.connections(OWNER).unwrap()[0].id, connection);
}

#[test]
fn blocked_generation_distinguishes_local_cancellation_and_lease_expiry_from_auth_revocation() {
    for reason in ["job-cancel", "editor-expiry", "auth-cancel", "auth-expiry"] {
        let fixture = Fixture::new("generation-block");
        let connection = fixture.connected();
        let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
        transport.authorize(OWNER, &connection, "fixture-discovered-model").unwrap();
        let cancelled = Arc::new(AtomicBool::new(false));
        let auth_cancelled = Arc::new(AtomicBool::new(false));
        let lease = EditorLease::new(Instant::now() + Duration::from_secs(30));
        let snapshot = object(vec![]);
        transport
            .begin(Generation {
                account: OWNER,
                connection: &connection,
                model: "fixture-discovered-model",
                prompt: "Fixture request",
                snapshot: &snapshot,
                scope: desen_agent::context::scope(desen_core::authoring::ScopeMode::Existing, Vec::new())
                    .unwrap(),
                authoring_revision: "2",
                cancelled: cancelled.clone(),
                auth_cancelled: auth_cancelled.clone(),
                auth_deadline: Instant::now()
                    + if reason == "auth-expiry" {
                        Duration::from_millis(250)
                    } else {
                        Duration::from_secs(30)
                    },
                editor_lease: lease.clone(),
            })
            .unwrap();
        let marker = fixture
            .adapter
            .0
            .config
            .root
            .join("profiles")
            .join(&connection)
            .join("config/generation-started");
        until(|| marker.exists().then_some(()));
        let expected = match reason {
            "job-cancel" => {
                cancelled.store(true, Ordering::Release);
                "InvalidState"
            }
            "editor-expiry" => {
                lease.set_deadline(Instant::now() - Duration::from_millis(1));
                "Missing"
            }
            "auth-cancel" => {
                auth_cancelled.store(true, Ordering::Release);
                "Reauthentication"
            }
            "auth-expiry" => "Reauthentication",
            _ => unreachable!(),
        };
        let failure = transport.next().unwrap_err();
        transport.cancel().unwrap();
        assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
        assert_eq!(format!("{:?}", failure.kind), expected, "{reason}");
    }
}

fn operations(fixture: &Fixture, connection: &str) -> Vec<String> {
    fs::read_to_string(
        fixture.adapter.0.config.root.join("profiles").join(connection).join("config/operations"),
    )
    .unwrap()
    .lines()
    .map(str::to_owned)
    .collect()
}

#[test]
fn login_catalog_is_handed_to_the_first_read_once_without_repeating_provider_io() {
    let fixture = Fixture::new("success");
    let connection = fixture.connected();
    let before = operations(&fixture, &connection);
    assert_eq!(before, ["status", "initialize"]);
    let first = fixture.adapter.connections(OWNER).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].models[0].id, "fixture-discovered-model");
    assert_eq!(operations(&fixture, &connection), before, "login already read this exact catalog");
    fixture.adapter.connections(OWNER).unwrap();
    assert_eq!(operations(&fixture, &connection).len(), before.len() + 2, "only the first read may reuse it");
}

#[test]
fn admission_and_worker_reuse_the_same_ready_conversation_without_restarting_discovery() {
    let mut policy = limits();
    policy.processes = 1;
    let fixture = Fixture::with_limits("success", policy);
    let connection = fixture.connected();
    let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
    let jobs = Jobs::new(Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap();
    let scope = Scope::authenticated(OWNER, "editor").unwrap();
    let queued = jobs.start(&scope, request(&connection), &mut *transport).unwrap();
    let admitted = operations(&fixture, &connection);
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 1);
    let status = jobs.run(&scope, &queued.id, "human-1", &mut *transport).unwrap();
    assert_eq!(status.phase, Phase::Completed, "{status:?}");
    assert_eq!(
        operations(&fixture, &connection),
        admitted,
        "worker must use the conversation admission readied"
    );
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
}

// This is a fake executable, not a provider call. It implements only the
// public CLI/SDK messages exercised by each test and records no real secrets.
const SCRIPT: &str = r##"#!/bin/sh
mode='@MODE@'
if [ "$mode" = duplex-burst ]; then
  IFS= read -r start || exit 1
  printf '%s\n' '{"ready":true}'
  /usr/bin/awk 'BEGIN {
    padding = ""
    for (i = 0; i < 2048; i++) padding = padding "b"
    for (i = 0; i < 256; i++) printf "{\"sequence\":%d,\"padding\":\"%s\"}\n", i, padding
  }'
  IFS= read -r reply || exit 1
  printf '{"accepted-bytes":%s}\n' "${#reply}"
  exit 0
fi
case "$1 $2" in
  'auth login')
    : > "$CLAUDE_CONFIG_DIR/login-started"
    if [ "$mode" = login-block ]; then while :; do /bin/sleep 1; done; fi
    : > "$CLAUDE_CONFIG_DIR/fixture-ready"
    exit 0 ;;
  'auth status')
    printf 'status\n' >> "$CLAUDE_CONFIG_DIR/operations"
    [ -f "$CLAUDE_CONFIG_DIR/fixture-ready" ] || exit 1
    if [ "$mode" = status-block ] && [ -f "$CLAUDE_CONFIG_DIR/block-status" ]; then
      while :; do /bin/sleep 1; done
    fi
    [ -z "${ANTHROPIC_API_KEY+x}${ANTHROPIC_AUTH_TOKEN+x}${CLAUDE_CODE_OAUTH_TOKEN+x}${CLAUDE_CODE_USE_BEDROCK+x}${CLAUDE_CODE_USE_VERTEX+x}" ] || exit 2
    [ "$HOME" != / ] && [ "$PWD" != / ] || exit 3
    printf private > "$CLAUDE_CONFIG_DIR/environment-proof"
    if [ "$mode" = api-key ]; then
      printf '%s\n' '{"loggedIn":true,"authMethod":"api_key","email":"designer@example.test"}'
    elif [ "$mode" = managed-key ]; then
      printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","apiKeySource":"/login managed key","email":"designer@example.test"}'
    elif [ "$mode" = third-party ]; then
      printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"bedrock","email":"designer@example.test"}'
    else
      printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","email":"designer@example.test"}'
    fi
    exit 0 ;;
  'auth logout') /bin/rm -f "$CLAUDE_CONFIG_DIR/fixture-ready"; exit 0 ;;
esac
if [ "$mode" = prompt-boundary ] || [ "$mode" = scope-http ]; then
  capture=catalog-arguments
  for argument in "$@"; do
    case "$argument" in --model=*) capture=model-arguments ;; esac
  done
  printf '%s\0' "$@" > "$CLAUDE_CONFIG_DIR/$capture"
fi
IFS= read -r initialize || exit 1
printf 'initialize\n' >> "$CLAUDE_CONFIG_DIR/operations"
id=$(printf '%s' "$initialize" | /usr/bin/sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
models='"models":[{"value":"fixture-discovered-model","displayName":"Fixture discovered model"}]'
if [ "$mode" = missing-models ]; then models='"commands":[]'; fi
if [ "$mode" = duplicate-models ]; then models='"models":[{"value":"a","displayName":"A"},{"value":"a","displayName":"B"}]'; fi
if [ "$mode" = commit-gate ]; then
  : > "$CLAUDE_CONFIG_DIR/initialize-pending"
  while [ ! -f "$CLAUDE_CONFIG_DIR/release-initialize" ]; do /bin/sleep 0.01; done
  : > "$CLAUDE_CONFIG_DIR/initialize-sent"
fi
account='"account":{"apiProvider":"firstParty"}'
if [ "$mode" = sdk-billing ]; then account='"account":{"apiProvider":"firstParty","apiKeySource":"ANTHROPIC_API_KEY"}'; fi
printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{%s,%s}}}\n' "$id" "$models" "$account"
ready=false
status_id=
reply_status() {
  printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{"mcpServers":[{"name":"desen","status":"connected","tools":[{"name":"desen_authoring"}]}]}}}\n' "$status_id"
  status_id=
}
read_control_reply() {
  while IFS= read -r reply; do
    case "$reply" in
      *'"subtype":"mcp_status"'*)
        status_id=$(printf '%s' "$reply" | /usr/bin/sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
        if [ "$ready" = true ]; then reply_status; fi ;;
      *'"type":"user"'*) exit 4 ;;
      *) return 0 ;;
    esac
  done
  exit 0
}
printf '%s\n' '{"type":"control_request","request_id":"mcp-init","request":{"subtype":"mcp_message","server_name":"desen","message":{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"fixture","version":"1"},"capabilities":{}}}}}'
read_control_reply
printf '%s\n' "$reply" > "$CLAUDE_CONFIG_DIR/mcp-initialize"
printf '%s\n' '{"type":"control_request","request_id":"mcp-ready","request":{"subtype":"mcp_message","server_name":"desen","message":{"jsonrpc":"2.0","method":"notifications/initialized"}}}'
read_control_reply
printf '%s\n' '{"type":"control_request","request_id":"mcp-list","request":{"subtype":"mcp_message","server_name":"desen","message":{"jsonrpc":"2.0","id":2,"method":"tools/list"}}}'
read_control_reply
printf '%s\n' "$reply" > "$CLAUDE_CONFIG_DIR/tool-schema"
ready=true
if [ -n "$status_id" ]; then reply_status; fi
IFS= read -r user || exit 0
if [ "$mode" = prompt-boundary ] || [ "$mode" = scope-http ]; then
  printf '%s\n' "$user" > "$CLAUDE_CONFIG_DIR/user-request"
fi
: > "$CLAUDE_CONFIG_DIR/generation-started"
if [ "$mode" = usage-final ] || [ "$mode" = usage-partial ] || [ "$mode" = usage-error ]; then
  for ignored in one two; do
    printf '%s\n' '{"type":"assistant","message":{"id":"private-message-id","content":[],"usage":{"input_tokens":10,"output_tokens":999,"cache_read_input_tokens":20,"cache_creation_input_tokens":5,"private-note":"private-usage-value"}}}'
  done
  printf '%s\n' '{"type":"rate_limit_event","rate_limit_info":{"status":"allowed_warning","resetsAt":1893456000,"rateLimitType":"five_hour","utilization":0.75,"private-note":"private-limit-value"}}'
  if [ "$mode" = usage-error ]; then
    printf '%s\n' '{"type":"result","subtype":"error_during_execution","is_error":true,"usage":{"input_tokens":0,"output_tokens":0,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}'
    exit 0
  fi
  if [ "$mode" = usage-partial ]; then exit 0; fi
fi
if [ "$mode" = generation-block ]; then while :; do /bin/sleep 1; done; fi
if [ "$mode" = eof ]; then exit 0; fi
case "$mode" in
  assistant-error-*)
    code=${mode#assistant-error-}
    printf '{"type":"assistant","error":"%s","message":{"content":[{"type":"text","text":"fixture-token-secret"}]}}\n' "$code"
    printf '%s\n' '{"type":"result","subtype":"success","is_error":true}'
    while IFS= read -r ignored; do :; done
    exit 0 ;;
esac
if [ "$mode" = scope-open ] || [ "$mode" = scope-http ]; then
  printf '%s\n' '{"type":"control_request","request_id":"open-existing","request":{"subtype":"mcp_message","server_name":"desen","message":{"jsonrpc":"2.0","id":"open-1","method":"tools/call","params":{"name":"desen_authoring","arguments":{"request":{"api":1,"method":"open","files":{"package.dsn":"desen 1"},"scope":{"mode":"existing"}}}}}}}'
  IFS= read -r reply || exit 1
  printf '%s\n' "$reply" > "$CLAUDE_CONFIG_DIR/open-existing-response"
  printf '%s\n' '{"type":"control_request","request_id":"open-unscoped","request":{"subtype":"mcp_message","server_name":"desen","message":{"jsonrpc":"2.0","id":"open-2","method":"tools/call","params":{"name":"desen_authoring","arguments":{"request":{"api":1,"method":"open","files":{"package.dsn":"desen 1"}}}}}}}'
  IFS= read -r reply || exit 1
  printf '%s\n' "$reply" > "$CLAUDE_CONFIG_DIR/open-unscoped-response"
fi
request='{"api":1,"method":"apply","expected_revision":"2","commands":[{"op":"set","target":"pages/home.dsn#home@content.text.value","value":"After"}]}'
if [ "$mode" = scope-http ]; then
  outside='{"api":1,"method":"apply","expected_revision":"2","commands":[{"op":"set","target":"pages/home.dsn#home@layout.flow","value":{"$desen":"vertical"}}]}'
  printf '{"type":"control_request","request_id":"edit-outside","request":{"subtype":"mcp_message","server_name":"desen","message":{"jsonrpc":"2.0","id":"outside","method":"tools/call","params":{"name":"desen_authoring","arguments":{"request":%s}}}}}\n' "$outside"
  IFS= read -r reply || exit 1
  printf '%s\n' "$reply" > "$CLAUDE_CONFIG_DIR/outside-response"
  request='{"api":1,"method":"apply","expected_revision":"2","commands":[{"op":"set","target":"pages/home.dsn#home/label@content.text.value","value":"After"}]}'
fi
if [ "$mode" = unsafe-id ]; then request='{"api":1,"id":1.0000000000000001,"method":"apply","expected_revision":"2","commands":[{"op":"set","target":"pages/home.dsn#home@content.text.value","value":"After"}]}'; fi
printf '{"type":"control_request","request_id":"edit-one","request":{"subtype":"mcp_message","server_name":"desen","message":{"jsonrpc":"2.0","id":"rpc-😀","method":"tools/call","params":{"name":"desen_authoring","arguments":{"request":%s}}}}}\n' "$request"
IFS= read -r reply || exit 1
printf '%s\n' "$reply" > "$CLAUDE_CONFIG_DIR/tool-response"
if [ "$mode" = usage-final ]; then
  printf '%s\n' '{"type":"result","subtype":"success","is_error":false,"usage":{"input_tokens":1000,"output_tokens":1000},"modelUsage":{"private-model-id":{"inputTokens":100,"outputTokens":40,"cacheReadInputTokens":200,"cacheCreationInputTokens":50,"costUSD":9,"private-note":"private-result-value"}}}'
else
  printf '%s\n' '{"type":"result","subtype":"success","is_error":false}'
fi
while IFS= read -r ignored; do :; done
"##;

fn measured_claude_usage(mode: &str) -> Json {
    let fixture = Fixture::new(mode);
    let connection = fixture.connected();
    let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
    let jobs = Jobs::new(Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap();
    let scope = Scope::authenticated(OWNER, "usage-editor").unwrap();
    let queued = jobs.start(&scope, request(&connection), &mut *transport).unwrap();
    let status = jobs.run(&scope, &queued.id, "human-1", &mut *transport).unwrap();
    crate::ai::http::test_status_json(status)
}

#[test]
fn measured_usage_prefers_final_claude_model_totals_without_adding_assistant_placeholders() {
    let status = measured_claude_usage("usage-final");
    assert_eq!(status.get("phase"), Some(&text("completed")));
    let usage = status.get("usage").expect("Actual SDK result usage must reach the job status");
    assert_eq!(usage.get("availability"), Some(&text("available")));
    for (key, expected) in [
        ("input-tokens", 350),
        ("uncached-input-tokens", 100),
        ("output-tokens", 40),
        ("cache-read-tokens", 200),
        ("cache-write-tokens", 50),
        ("total-tokens", 390),
    ] {
        assert_eq!(usage.get(key), Some(&Json::Number(expected as f64)), "{key}");
    }
    assert_eq!(usage.get("reasoning-tokens"), Some(&Json::Null));
    assert!(!usage.to_text().contains("private-"));
}

#[test]
fn measured_usage_deduplicates_claude_input_and_retains_real_limits_after_interruption() {
    for mode in ["usage-partial", "usage-error"] {
        let status = measured_claude_usage(mode);
        assert_eq!(status.get("phase"), Some(&text("failed")));
        let usage = status.get("usage").expect("Interrupted SDK usage remains partial and observable");
        assert_eq!(usage.get("availability"), Some(&text("partial")));
        for (key, expected) in [
            ("input-tokens", 35),
            ("uncached-input-tokens", 10),
            ("cache-read-tokens", 20),
            ("cache-write-tokens", 5),
        ] {
            assert_eq!(usage.get(key), Some(&Json::Number(expected as f64)), "{key}");
        }
        assert_eq!(usage.get("output-tokens"), Some(&Json::Null), "assistant output_tokens is a placeholder");
        assert_eq!(usage.get("total-tokens"), Some(&Json::Null));
        let Json::Array(limits) = usage.get("limits").unwrap() else { panic!("limit observations") };
        assert_eq!(limits.len(), 1);
        assert_eq!(limits[0].get("state"), Some(&text("warning")));
        assert_eq!(limits[0].get("window"), Some(&text("five-hour")));
        assert_eq!(limits[0].get("utilization"), Some(&Json::Number(0.75)));
        assert_eq!(limits[0].get("resets-at-ms"), Some(&Json::Number(1893456000000.0)));
        assert!(!usage.to_text().contains("private-"));
    }
    // Preserve observation time when concurrent jobs finish in reverse order.
    let fixture = Fixture::new("success");
    let store = crate::ai::usage::Store::new(fixture.root.join("usage"));
    let observation = |state| {
        object(vec![(
            "rate_limit_info",
            object(vec![("status", text(state)), ("rateLimitType", text("five_hour"))]),
        )])
    };
    let mut old = crate::ai::usage::Snapshot::default();
    old.observe_claude_limit(&observation("allowed"), "fixture-connection");
    thread::sleep(Duration::from_millis(3));
    let mut new = crate::ai::usage::Snapshot::default();
    new.observe_claude_limit(&observation("rejected"), "fixture-connection");
    let new_json = new.json();
    store.record(OWNER, "new-job", Provider::Claude, &new);
    store.record(OWNER, "old-job-finishing-later", Provider::Claude, &old);
    let overview = store.overview(OWNER).unwrap();
    let Some(Json::Array(providers)) = overview.get("providers") else { panic!("provider usage") };
    assert_eq!(
        providers[0].get("limits"),
        new_json.get("limits"),
        "completion order must not replace newer observations"
    );
}
