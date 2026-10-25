#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::VecDeque;
use std::sync::mpsc;

use super::*;

const MANIFEST: &str =
    "desen 1\n\npackage acme/ai-test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const PAGE: &str = "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n\n  // Keep the human note.\n  thing label\n    content.text.value: \"Before\"\n";

struct CatalogFixture {
    provider: Provider,
    entered: Option<mpsc::Sender<()>>,
    release: Option<Mutex<mpsc::Receiver<()>>>,
    fail: bool,
}

impl http::Factory for CatalogFixture {
    fn providers(&self, _: &str) -> Result<Vec<http::ProviderStatus>, Failure> {
        Ok(Vec::new())
    }
    fn transport(&self, _: &str, _: &str) -> Result<Box<dyn Transport + Send>, Failure> {
        Err(Failure::new(FailureKind::Unconfigured))
    }
    fn connections(&self, _: &str) -> Result<Vec<http::Connection>, Failure> {
        if let Some(entered) = &self.entered {
            entered.send(()).unwrap();
        }
        if let Some(release) = &self.release {
            release.lock().unwrap().recv().unwrap();
        }
        if self.fail {
            return Err(Failure::new(FailureKind::Unavailable));
        }
        Ok(vec![http::Connection {
            revoked: None,
            id: format!("{:?}-fixture", self.provider),
            label: "Fixture account".into(),
            provider: self.provider,
            models: vec![http::Model { id: "actual-model".into(), label: "Actual model".into() }],
        }])
    }
}

#[test]
fn provider_catalogs_are_requested_in_parallel() {
    use http::Factory;
    let (first_tx, first_rx) = mpsc::channel();
    let (second_tx, second_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let providers = providers::Providers::new(
        Some(Arc::new(CatalogFixture {
            provider: Provider::ChatGpt,
            entered: Some(first_tx),
            release: Some(Mutex::new(release_rx)),
            fail: false,
        })),
        Some(Arc::new(CatalogFixture {
            provider: Provider::Claude,
            entered: Some(second_tx),
            release: None,
            fail: false,
        })),
    );
    let query = std::thread::spawn(move || providers.connections("account"));
    first_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    let overlapped = second_rx.recv_timeout(std::time::Duration::from_millis(500)).is_ok();
    release_tx.send(()).unwrap();
    let rows = query.join().unwrap().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(overlapped, "the second catalog must enter while the first is blocked");
    assert_eq!(rows[0].provider, Provider::ChatGpt);
    assert_eq!(rows[1].provider, Provider::Claude);
}

#[test]
fn unavailable_provider_catalog_does_not_hide_healthy_models() {
    use http::Factory;
    let providers = providers::Providers::new(
        Some(Arc::new(CatalogFixture {
            provider: Provider::ChatGpt,
            entered: None,
            release: None,
            fail: true,
        })),
        Some(Arc::new(CatalogFixture {
            provider: Provider::Claude,
            entered: None,
            release: None,
            fail: false,
        })),
    );
    let result = providers.connections("account");
    assert!(result.is_ok(), "an unavailable provider must not discard a healthy catalog: {result:?}");
    let rows = result.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].provider, Provider::Claude);
    assert_eq!(rows[0].models[0].id, "actual-model");
}

fn jobs() -> Jobs {
    Jobs::new(Limits { jobs: 4, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 }).unwrap()
}
fn scope(account: &str, editor: &str) -> Scope {
    Scope::authenticated(account, editor).unwrap()
}
fn deadline() -> std::time::Instant {
    std::time::Instant::now() + std::time::Duration::from_secs(60)
}
fn text(value: &str) -> Json {
    Json::String(value.into())
}
fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(name, value)| (name.into(), value)).collect())
}
fn start() -> Start {
    Start {
        live: false,
        connection: "connection".into(),
        model: "selected-model".into(),
        prompt: "Change the label".into(),
        live_revision: "live-human-17".into(),
        files: object(vec![
            ("package.dsn", text(MANIFEST)),
            ("pages/home.dsn", text(PAGE)),
            ("assets/images/mark.png", object(vec![("base64", text("AP8=")), ("mime", text("image/png"))])),
        ]),
        page: Some("pages/home.dsn".into()),
        selection: Some("pages/home.dsn#home/label".into()),
        scope: desen_agent::context::scope(desen_core::authoring::ScopeMode::Existing, Vec::new()).unwrap(),
    }
}
fn apply(revision: &str, source: Json) -> ProviderEvent {
    ProviderEvent::ToolCall {
        id: format!("edit-{revision}"),
        request: object(vec![
            ("api", Json::Number(1.0)),
            ("method", text("apply")),
            ("expected_revision", text(revision)),
            (
                "commands",
                Json::Array(vec![object(vec![
                    ("op", text("set")),
                    ("target", text("pages/home.dsn#home/label@content.text.value")),
                    ("value", source),
                ])]),
            ),
        ]),
    }
}

fn diagnostic_child(test: &str, case: &str) -> String {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("DESEN_TEST_AUTHORING_DIAGNOSTIC", case)
        .output()
        .unwrap();
    assert!(output.status.success(), "child failed: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stderr).unwrap()
}

fn diagnostic_summary(stderr: &str) -> Json {
    let mut summaries = stderr.lines().filter_map(|line| line.strip_prefix("Desen AI authoring rejected: "));
    let summary = summaries.next().expect("InvalidProposal must report bounded authoring diagnostics");
    assert!(summaries.next().is_none(), "one summary per failed job");
    desen_core::base::json::parse(summary).unwrap()
}

fn diagnostic_job(case: &str) {
    let mut request = start();
    request.prompt = "private-designer-prompt".into();
    let tool = |id: &str, fields| ProviderEvent::ToolCall { id: id.into(), request: object(fields) };
    let mut events = match case {
        "zero" => Vec::new(),
        "rejected" => vec![
            tool("private-capability-id", vec![("api", Json::Number(1.0)), ("method", text("capabilities"))]),
            tool("private-inspect-id", vec![("api", Json::Number(1.0)), ("method", text("inspect"))]),
            tool(
                "private-method-id",
                vec![("api", Json::Number(1.0)), ("method", text("private-method\nforged-log"))],
            ),
            apply("private-revision", text("private-value")),
            tool(
                "private-apply-id",
                vec![
                    ("api", Json::Number(1.0)),
                    ("method", text("apply")),
                    ("expected_revision", text("2")),
                    ("commands", Json::Array(Vec::new())),
                    ("private-field", text("private-source")),
                ],
            ),
        ],
        "accepted-unchanged" => vec![apply("2", text("Before"))],
        "accepted-changed" => vec![apply("2", text("After"))],
        _ => panic!("unknown child case"),
    };
    events.push(ProviderEvent::Completed);
    let jobs = jobs();
    let owner = scope("alice", "editor");
    let mut transport = TestTransport::events(events);
    let queued = jobs.start(&owner, request, &mut transport).unwrap();
    let status = jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap();
    if case == "accepted-changed" {
        assert_eq!(status.phase, Phase::Completed, "{status:?}");
        assert!(status.proposal.is_some());
    } else {
        assert_eq!(status.phase, Phase::Failed, "{status:?}");
        assert_eq!(status.failure.unwrap().kind, FailureKind::InvalidProposal);
        assert!(status.proposal.is_none());
    }
}

#[test]
fn invalid_proposal_diagnostics_distinguish_zero_authoring_calls() {
    const NAME: &str = "ai::tests::invalid_proposal_diagnostics_distinguish_zero_authoring_calls";
    if std::env::var("DESEN_TEST_AUTHORING_DIAGNOSTIC").as_deref() == Ok("zero") {
        diagnostic_job("zero");
        return;
    }
    assert_eq!(
        diagnostic_summary(&diagnostic_child(NAME, "zero")),
        object(vec![
            ("calls", Json::Number(0.0)),
            ("accepted_transactions", Json::Number(0.0)),
            ("methods", object(Vec::new())),
            ("errors", object(Vec::new())),
        ])
    );
}

#[test]
fn invalid_proposal_diagnostics_count_rejected_apply_without_private_text() {
    const NAME: &str = "ai::tests::invalid_proposal_diagnostics_count_rejected_apply_without_private_text";
    if std::env::var("DESEN_TEST_AUTHORING_DIAGNOSTIC").as_deref() == Ok("rejected") {
        diagnostic_job("rejected");
        return;
    }
    let stderr = diagnostic_child(NAME, "rejected");
    let summary = diagnostic_summary(&stderr);
    assert_eq!(summary.get("calls"), Some(&Json::Number(5.0)));
    assert_eq!(summary.get("accepted_transactions"), Some(&Json::Number(0.0)));
    assert_eq!(
        summary.get("methods"),
        Some(&object(vec![
            ("capabilities", object(vec![("ok", Json::Number(1.0)), ("error", Json::Number(0.0))])),
            ("inspect", object(vec![("ok", Json::Number(1.0)), ("error", Json::Number(0.0))])),
            ("apply", object(vec![("ok", Json::Number(0.0)), ("error", Json::Number(2.0))])),
            ("other", object(vec![("ok", Json::Number(0.0)), ("error", Json::Number(1.0))])),
        ]))
    );
    assert_eq!(
        summary.get("errors"),
        Some(&object(vec![
            ("invalid-request", Json::Number(1.0)),
            ("stale-revision", Json::Number(1.0)),
            ("unsupported-method", Json::Number(1.0)),
        ]))
    );
    assert!(!stderr.contains("private-"));
    assert!(!stderr.contains("forged-log"));
}

#[test]
fn invalid_proposal_diagnostics_distinguish_accepted_private_apply_and_success_is_silent() {
    const NAME: &str =
        "ai::tests::invalid_proposal_diagnostics_distinguish_accepted_private_apply_and_success_is_silent";
    if let Ok(case) = std::env::var("DESEN_TEST_AUTHORING_DIAGNOSTIC") {
        diagnostic_job(&case);
        return;
    }
    let stderr = diagnostic_child(NAME, "accepted-unchanged");
    assert!(stderr.contains("Desen AI proposal rejected: unchanged-source"));
    let summary = diagnostic_summary(&stderr);
    assert_eq!(summary.get("calls"), Some(&Json::Number(1.0)));
    assert_eq!(summary.get("accepted_transactions"), Some(&Json::Number(1.0)));
    assert_eq!(
        summary.get("methods").unwrap().get("apply"),
        Some(&object(vec![("ok", Json::Number(1.0)), ("error", Json::Number(0.0))]))
    );
    assert_eq!(summary.get("errors"), Some(&object(Vec::new())));
    let success = diagnostic_child(NAME, "accepted-changed");
    assert!(!success.contains("Desen AI authoring rejected:"));
    assert!(!success.contains("Desen AI proposal rejected:"));
}

fn terminal_diagnostic_job(case: &str, kind: FailureKind) {
    let events = match case {
        "zero" => Vec::new(),
        "mixed" => vec![
            apply("private-stale-revision", text("private-rejected-source")),
            apply("2", text("private-accepted-source")),
            ProviderEvent::ToolCall {
                id: "private-call-id".into(),
                request: object(vec![
                    ("api", Json::Number(1.0)),
                    ("method", text("private-method\nforged-log")),
                ]),
            },
        ],
        _ => panic!("unknown child case"),
    };
    let mut transport = TestTransport::events(events);
    transport.events.push_back(Err(Failure::new(kind)));
    let mut request = start();
    request.prompt = "private-designer-prompt".into();
    let jobs = jobs();
    let owner = scope("alice", "editor");
    let queued = jobs.start(&owner, request, &mut transport).unwrap();
    let status = jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap();
    assert_eq!(status.phase, Phase::Failed, "{status:?}");
    assert_eq!(status.failure.unwrap().kind, kind);
    assert!(status.proposal.is_none());
    assert!(transport.begun);
    assert!(transport.events.is_empty());
    assert_eq!(transport.cancel_count, 1);
    if case == "mixed" {
        assert_eq!(transport.results.len(), 3);
        assert_eq!(transport.results[0].get("ok"), Some(&Json::Bool(false)));
        assert_eq!(transport.results[1].get("ok"), Some(&Json::Bool(true)));
        assert_eq!(transport.results[2].get("ok"), Some(&Json::Bool(false)));
    } else {
        assert!(transport.results.is_empty());
    }
}

fn terminal_diagnostics(test: &str, kind: FailureKind) {
    if let Ok(case) = std::env::var("DESEN_TEST_AUTHORING_DIAGNOSTIC") {
        terminal_diagnostic_job(&case, kind);
        return;
    }
    for case in ["zero", "mixed"] {
        let stderr = diagnostic_child(test, case);
        let expected = if case == "zero" {
            object(vec![
                ("calls", Json::Number(0.0)),
                ("accepted_transactions", Json::Number(0.0)),
                ("methods", object(Vec::new())),
                ("errors", object(Vec::new())),
            ])
        } else {
            object(vec![
                ("calls", Json::Number(3.0)),
                ("accepted_transactions", Json::Number(1.0)),
                (
                    "methods",
                    object(vec![
                        ("apply", object(vec![("ok", Json::Number(1.0)), ("error", Json::Number(1.0))])),
                        ("other", object(vec![("ok", Json::Number(0.0)), ("error", Json::Number(1.0))])),
                    ]),
                ),
                (
                    "errors",
                    object(vec![
                        ("stale-revision", Json::Number(1.0)),
                        ("unsupported-method", Json::Number(1.0)),
                    ]),
                ),
            ])
        };
        assert_eq!(diagnostic_summary(&stderr), expected);
        assert!(!stderr.contains("private-"));
        assert!(!stderr.contains("forged-log"));
        assert!(!stderr.contains("Desen AI proposal rejected:"));
    }
}

#[test]
fn resource_limit_diagnostics_preserve_authoring_progress_without_private_text() {
    terminal_diagnostics(
        "ai::tests::resource_limit_diagnostics_preserve_authoring_progress_without_private_text",
        FailureKind::ResourceLimit,
    );
}

#[test]
fn timeout_diagnostics_preserve_authoring_progress_without_private_text() {
    terminal_diagnostics(
        "ai::tests::timeout_diagnostics_preserve_authoring_progress_without_private_text",
        FailureKind::Timeout,
    );
}

struct TestTransport {
    events: VecDeque<Result<Option<ProviderEvent>, Failure>>,
    results: Vec<Json>,
    cancel_count: usize,
    begun: bool,
    authorizations: usize,
}
impl TestTransport {
    fn events(events: Vec<ProviderEvent>) -> Self {
        Self {
            events: events.into_iter().map(|event| Ok(Some(event))).collect(),
            results: Vec::new(),
            cancel_count: 0,
            begun: false,
            authorizations: 0,
        }
    }
}
impl Transport for TestTransport {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure> {
        self.authorizations += 1;
        if account != "alice" || connection != "connection" || model != "selected-model" {
            return Err(Failure::new(FailureKind::Permission));
        }
        Ok(Provider::ChatGpt)
    }
    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        assert_eq!(generation.account, "alice");
        assert_eq!(generation.model, "selected-model");
        assert_eq!(generation.authoring_revision, "2");
        assert!(generation.snapshot.get("files").is_some());
        assert!(!generation.snapshot.to_text().contains("do-not-send"));
        assert!(!generation.is_cancelled());
        self.begun = true;
        Ok(())
    }
    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        self.events.pop_front().unwrap_or(Ok(None))
    }
    fn tool_result(&mut self, _: &str, result: &Json) -> Result<(), Failure> {
        self.results.push(result.clone());
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        self.cancel_count += 1;
        Ok(())
    }
}

#[test]
fn unconfigured_providers_never_create_a_fake_job_or_subscription() {
    let jobs = jobs();
    let owner = scope("alice", "editor");
    for (provider, expected) in
        [(Provider::ChatGpt, FailureKind::Unconfigured), (Provider::Claude, FailureKind::ApprovalRequired)]
    {
        let error = jobs.start(&owner, start(), &mut Unconfigured { provider }).unwrap_err();
        assert_eq!(error.kind, expected);
    }
    assert!(jobs.inner.lock().unwrap().is_empty());
}

#[test]
fn generation_returns_existing_commands_replayed_atomically_with_notes_and_binary() {
    let jobs = jobs();
    let owner = scope("alice", "editor");
    // Seeding the requested selection advances the private Session to revision 2.
    let mut transport = TestTransport::events(vec![apply("2", text("After")), ProviderEvent::Completed]);
    let queued = jobs.start(&owner, start(), &mut transport).unwrap();
    let status = jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap();
    assert_eq!(status.phase, Phase::Completed, "{status:#?}");
    assert!(transport.begun);
    let proposal = status.proposal.unwrap();
    assert_eq!(proposal.expected_live_revision, "live-human-17");
    let Json::Array(commands) = &proposal.commands else { panic!("not typed commands") };
    assert!(commands.iter().any(|command| command.get("op") == Some(&text("set"))));
    let mut replay = worker::open(&start()).unwrap();
    let revision = replay.revision().unwrap();
    let actual = worker::call(
        &mut replay,
        "apply",
        vec![("expected_revision", text(&revision)), ("commands", proposal.commands.clone())],
    )
    .unwrap();
    assert_eq!(actual, proposal.preview);
    let files = actual.get("files").unwrap();
    assert_eq!(files.get("assets/images/mark.png"), start().files.get("assets/images/mark.png"));
    let Json::String(page) = files.get("pages/home.dsn").unwrap() else { panic!("not source") };
    assert!(page.contains("// Keep the human note."));
    assert!(page.contains("\"After\""));
}

#[test]
fn releasing_a_completed_live_job_frees_its_capacity_before_returning() {
    let jobs = Jobs::new(Limits { jobs: 1, jobs_per_scope: 1, steps: 4, bytes: 2 << 20 }).unwrap();
    let owner = scope("alice", "editor");
    let mut request = start();
    request.live = true;
    let mut transport = TestTransport::events(vec![apply("2", text("After")), ProviderEvent::Completed]);
    let queued = jobs.start(&owner, request, &mut transport).unwrap();
    let runner = jobs.clone();
    let runner_owner = owner.clone();
    let id = queued.id.clone();
    let worker = std::thread::spawn(move || runner.run(&runner_owner, &id, "live-human-17", &mut transport));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let ready = {
            let rows = jobs.inner.lock().unwrap();
            let row = rows.get(&queued.id).unwrap();
            row.status.phase == Phase::Completed && row.delivery.as_ref().is_some_and(|d| d.waiting)
        };
        if ready {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the real worker must reach its retained Session");
        std::thread::yield_now();
    }
    jobs.remove(&owner, &queued.id).unwrap();
    let mut next_transport = TestTransport::events(Vec::new());
    let next = jobs.start(&owner, start(), &mut next_transport);
    worker.join().unwrap().unwrap();
    assert!(next.is_ok(), "successful release must free the existing capacity immediately: {next:?}");
    jobs.cancel_editor(&owner).unwrap();
}

#[test]
fn binary_asset_identity_and_order_only_edits_are_preserved_by_the_typed_replay() {
    let mut request = start();
    let Json::Object(files) = &mut request.files else { panic!("files") };
    let (_, Json::String(page)) = files.iter_mut().find(|(path, _)| path == "pages/home.dsn").unwrap() else {
        panic!("page source")
    };
    *page = page
        .replace("  structure.screen: true", "  identity.metadata: { a: 1, b: 2 }\n  structure.screen: true");
    let initial = worker::open(&request).unwrap();
    let reopened = worker::open(&request).unwrap();
    assert!(
        !initial.document().unwrap().same(reopened.document().unwrap()),
        "equal binary bytes opened twice retain distinct file identities"
    );
    let mut transport = TestTransport::events(vec![
        ProviderEvent::ToolCall {
            id: "reorder".into(),
            request: object(vec![
                ("api", Json::Number(1.0)),
                ("method", text("apply")),
                ("expected_revision", text("2")),
                (
                    "commands",
                    Json::Array(vec![object(vec![
                        ("op", text("set")),
                        ("target", text("pages/home.dsn#home@identity.metadata")),
                        ("value", object(vec![("$desen", text("{ b: 2, a: 1 }"))])),
                    ])]),
                ),
            ]),
        },
        ProviderEvent::Completed,
    ]);
    let jobs = jobs();
    let owner = scope("alice", "editor");
    let queued = jobs.start(&owner, request.clone(), &mut transport).unwrap();
    let status = jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap();
    assert_eq!(status.phase, Phase::Completed, "{status:#?}");
    let proposal = status.proposal.unwrap();
    let files = proposal.preview.get("files").unwrap();
    let Json::String(page) = files.get("pages/home.dsn").unwrap() else { panic!("page source") };
    assert!(page.contains("identity.metadata: { b: 2, a: 1 }"), "{page}");
    assert!(page.contains("// Keep the human note."));
    assert_eq!(files.get("assets/images/mark.png"), request.files.get("assets/images/mark.png"));
}

#[test]
fn account_and_live_editor_scope_hide_job_existence() {
    let jobs = jobs();
    let owner = scope("alice", "editor");
    let mut transport = TestTransport::events(Vec::new());
    let queued = jobs.start(&owner, start(), &mut transport).unwrap();
    for other in [scope("bob", "editor"), scope("alice", "another-editor")] {
        assert_eq!(jobs.status(&other, &queued.id, "live-human-17").unwrap_err().kind, FailureKind::Missing);
        assert_eq!(jobs.cancel(&other, &queued.id).unwrap_err().kind, FailureKind::Missing);
        assert_eq!(jobs.remove(&other, &queued.id).unwrap_err().kind, FailureKind::Missing);
    }
    assert_eq!(jobs.status(&owner, &queued.id, "live-human-17").unwrap().phase, Phase::Queued);
}

#[test]
fn live_revision_changes_reject_completed_proposals_and_prevent_starting_old_work() {
    let jobs = jobs();
    let owner = scope("alice", "editor");
    let mut transport = TestTransport::events(vec![apply("2", text("After")), ProviderEvent::Completed]);
    let queued = jobs.start(&owner, start(), &mut transport).unwrap();
    assert_eq!(
        jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap().phase,
        Phase::Completed
    );
    let changed = jobs.status(&owner, &queued.id, "live-human-18").unwrap();
    assert_eq!(changed.phase, Phase::Stale);
    assert!(changed.proposal.is_none());
    assert_eq!(
        jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap_err().kind,
        FailureKind::InvalidState
    );
}

#[test]
fn interrupted_stream_and_provider_limits_are_failures_without_partial_proposal() {
    for failure in [
        None,
        Some(Failure {
            kind: FailureKind::Quota,
            http_status: Some(429),
            provider_code: Some("quota_exceeded".into()),
            request_id: Some("req-1".into()),
        }),
    ] {
        let jobs = jobs();
        let owner = scope("alice", "editor");
        let mut transport = TestTransport::events(vec![apply("2", text("Partial"))]);
        if let Some(failure) = failure {
            transport.events.push_back(Err(failure));
        }
        let queued = jobs.start(&owner, start(), &mut transport).unwrap();
        let status = jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap();
        assert_eq!(status.phase, Phase::Failed);
        assert!(status.proposal.is_none());
        assert!(matches!(status.failure.unwrap().kind, FailureKind::Quota | FailureKind::InterruptedStream));
    }
}

struct BlockingTransport {
    entered: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
    inner: TestTransport,
}
impl Transport for BlockingTransport {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure> {
        self.inner.authorize(account, connection, model)
    }
    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        self.inner.begin(generation)
    }
    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        self.entered.send(()).unwrap();
        self.release.recv().unwrap();
        Ok(Some(ProviderEvent::Completed))
    }
    fn tool_result(&mut self, id: &str, response: &Json) -> Result<(), Failure> {
        self.inner.tool_result(id, response)
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        self.inner.cancel()
    }
}

#[test]
fn cancel_and_status_proceed_during_provider_wait_and_late_completion_is_discarded() {
    let jobs = jobs();
    let owner = scope("alice", "editor");
    let mut access = TestTransport::events(Vec::new());
    let queued = jobs.start(&owner, start(), &mut access).unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let runner = jobs.clone();
    let runner_owner = owner.clone();
    let id = queued.id.clone();
    let worker = std::thread::spawn(move || {
        let mut transport = BlockingTransport {
            entered: entered_tx,
            release: release_rx,
            inner: TestTransport::events(Vec::new()),
        };
        let result = runner.run(&runner_owner, &id, "live-human-17", &mut transport).unwrap();
        assert_eq!(transport.inner.cancel_count, 1);
        result
    });
    entered_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    assert_eq!(jobs.status(&owner, &queued.id, "live-human-17").unwrap().phase, Phase::Running);
    assert_eq!(jobs.cancel(&owner, &queued.id).unwrap().phase, Phase::Cancelled);
    assert_eq!(jobs.remove(&owner, &queued.id).unwrap_err().kind, FailureKind::InvalidState);
    let mut other = TestTransport::events(Vec::new());
    jobs.start(&owner, start(), &mut other).unwrap();
    assert_eq!(jobs.start(&owner, start(), &mut other).unwrap_err().kind, FailureKind::ResourceLimit);
    release_tx.send(()).unwrap();
    let status = worker.join().unwrap();
    assert_eq!(status.phase, Phase::Cancelled);
    assert!(status.proposal.is_none());
    jobs.remove(&owner, &queued.id).unwrap();
    jobs.start(&owner, start(), &mut other).unwrap();
}

#[test]
fn job_and_event_limits_are_bounded_and_completed_jobs_can_be_removed() {
    let jobs = jobs();
    let owner = scope("alice", "editor");
    let mut transport = TestTransport::events(Vec::new());
    let a = jobs.start(&owner, start(), &mut transport).unwrap();
    let b = jobs.start(&owner, start(), &mut transport).unwrap();
    assert_eq!(jobs.start(&owner, start(), &mut transport).unwrap_err().kind, FailureKind::ResourceLimit);
    assert_eq!(jobs.remove(&owner, &a.id).unwrap_err().kind, FailureKind::InvalidState);
    jobs.cancel(&owner, &a.id).unwrap();
    jobs.remove(&owner, &a.id).unwrap();
    let mut repeated = TestTransport::events(vec![ProviderEvent::Progress("Working".into()); 33]);
    let status = jobs.run(&owner, &b.id, "live-human-17", &mut repeated).unwrap();
    assert_eq!(status.phase, Phase::Failed);
    assert_eq!(status.failure.unwrap().kind, FailureKind::ResourceLimit);
    assert_eq!(repeated.cancel_count, 1);
}

#[test]
fn every_failure_after_provider_begin_attempts_stream_cleanup_once() {
    for events in [
        vec![ProviderEvent::Progress("x".repeat((2 << 20) + 1))],
        vec![
            ProviderEvent::ToolCall {
                id: "same".into(),
                request: object(vec![("api", Json::Number(1.0)), ("method", text("capabilities"))])
            };
            2
        ],
    ] {
        let jobs = jobs();
        let owner = scope("alice", "editor");
        let mut transport = TestTransport::events(events);
        let queued = jobs.start(&owner, start(), &mut transport).unwrap();
        let status = jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap();
        assert_eq!(status.phase, Phase::Failed);
        assert_eq!(transport.cancel_count, 1);
    }
}

#[test]
fn ignored_files_are_preserved_for_replay_and_excluded_from_all_model_context() {
    let jobs = jobs();
    let owner = scope("alice", "editor");
    let mut request = start();
    let Json::Object(files) = &mut request.files else { panic!("files") };
    files.push((".private/secret".into(), text("do-not-send")));
    let mut transport = TestTransport::events(vec![
        ProviderEvent::ToolCall {
            id: "read".into(),
            request: object(vec![("api", Json::Number(1.0)), ("method", text("inspect"))]),
        },
        apply("2", text("After")),
        ProviderEvent::Completed,
    ]);
    let queued = jobs.start(&owner, request, &mut transport).unwrap();
    let status = jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap();
    assert_eq!(status.phase, Phase::Completed, "{status:#?}");
    assert!(transport.results.iter().all(|response| !response.to_text().contains("do-not-send")));
    assert_eq!(
        status.proposal.unwrap().preview.get("files").unwrap().get(".private/secret"),
        Some(&text("do-not-send"))
    );
}

fn decode_inputs(inputs: &Json) -> desen_core::value::Value {
    use desen_core::value::{Record, Value};
    let Json::Array(inputs) = inputs else { panic!("command inputs") };
    Value::list(
        inputs
            .iter()
            .map(|input| {
                let optional = |name| match input.get(name) {
                    Some(Json::String(value)) => Value::text(value),
                    Some(Json::Number(value)) => Value::Number(*value),
                    _ => Value::None,
                };
                let symbol = |name| match input.get(name) {
                    Some(Json::String(value)) => Value::symbol(value),
                    _ => Value::None,
                };
                let value = match input.get("value-source") {
                    Some(Json::String(source)) => {
                        if input.get("value-kind") == Some(&text("type")) {
                            desen_core::syntax::parse_type(source).unwrap()
                        } else {
                            let key = match input.get("value-key") {
                                Some(Json::String(key)) => key.as_str(),
                                _ => "value",
                            };
                            desen_core::syntax::parse_value(key, source).unwrap()
                        }
                    }
                    _ => Value::None,
                };
                let ty = match input.get("type-source") {
                    Some(Json::String(source)) => desen_core::syntax::parse_type(source).unwrap(),
                    _ => Value::None,
                };
                Value::record(
                    [
                        ("op".into(), symbol("op")),
                        ("target".into(), optional("target")),
                        ("placement".into(), Value::None),
                        ("kind".into(), symbol("kind")),
                        ("name".into(), optional("name")),
                        ("x".into(), optional("x")),
                        ("y".into(), optional("y")),
                        ("value".into(), value),
                        ("type".into(), ty),
                    ]
                    .into_iter()
                    .collect::<Record>(),
                )
            })
            .collect(),
    )
}

#[test]
fn typed_contract_sources_decode_with_existing_parsers_preserving_types_actions_and_map_order() {
    use desen_core::authoring::CommandTransaction;
    use desen_core::editor::{self, Command, CreateKind, LineRef};
    use desen_core::value::Value;
    let commands = vec![
        Command::CreateTyped(
            CreateKind::ActionMember,
            "submit".into(),
            desen_core::syntax::parse_type("list<{ title: text }>").unwrap(),
        ),
        Command::SetDeclaration(
            "types.dsn#type:Draft/field:title".into(),
            desen_core::syntax::parse_type("text?").unwrap(),
        ),
        Command::Set(
            LineRef::from_identity("pages/home.dsn#home@interaction.pointer.click").unwrap(),
            desen_core::syntax::parse_value("interaction.pointer.click", "set $enabled = true").unwrap(),
        ),
        Command::Set(
            LineRef::from_identity("pages/home.dsn#home@state.local").unwrap(),
            desen_core::syntax::parse_value("state.local", "{ $enabled = false, $name: text }").unwrap(),
        ),
        Command::Set(
            LineRef::from_identity("pages/home.dsn#home@identity.metadata").unwrap(),
            desen_core::syntax::parse_value("value", "{ z: red, a: \"red\", type: blue }").unwrap(),
        ),
    ]
    .iter()
    .map(editor::command_value)
    .collect::<Vec<_>>();
    let transaction =
        CommandTransaction { commands: Value::list(commands), page: None, selection: None, atomic: true };
    let input = worker::command_inputs(&transaction).unwrap();
    let decoded = decode_inputs(&input);
    let types = desen_core::check::engine_types();
    let command_type = desen_core::types::Type::List(Box::new(desen_core::types::Type::Named(
        desen_core::types::TypeName::engine("Command"),
    )));
    let expected = desen_core::eval::convert(transaction.commands, &command_type, &types).unwrap();
    let actual = desen_core::eval::convert(decoded, &command_type, &types).unwrap();
    assert!(expected.same(&actual), "{expected:#?}\n{actual:#?}");
}

#[test]
fn authentication_sessions_isolate_same_account_and_logout_reclaims_only_its_jobs() {
    let jobs = jobs();
    let flag_a = Arc::new(AtomicBool::new(false));
    let flag_b = Arc::new(AtomicBool::new(false));
    let a = Scope::for_session("alice", "device-a", flag_a.clone(), deadline(), "editor").unwrap();
    let b = Scope::for_session("alice", "device-b", flag_b.clone(), deadline(), "editor").unwrap();
    let mut transport = TestTransport::events(Vec::new());
    let job_a = jobs.start(&a, start(), &mut transport).unwrap();
    let job_b = jobs.start(&b, start(), &mut transport).unwrap();
    assert_eq!(jobs.status(&b, &job_a.id, "live-human-17").unwrap_err().kind, FailureKind::Missing);
    flag_a.store(true, Ordering::Release);
    jobs.cancel_session("alice", "device-a").unwrap();
    assert_eq!(jobs.status(&a, &job_a.id, "live-human-17").unwrap_err().kind, FailureKind::Missing);
    assert_eq!(jobs.status(&b, &job_b.id, "live-human-17").unwrap().phase, Phase::Queued);
    assert!(!flag_b.load(Ordering::Acquire));
    assert_eq!(jobs.start(&a, start(), &mut transport).unwrap_err().kind, FailureKind::Reauthentication);
}

struct RevokeDuringAuthorization {
    flag: Arc<AtomicBool>,
    inner: TestTransport,
}
impl Transport for RevokeDuringAuthorization {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure> {
        let provider = self.inner.authorize(account, connection, model)?;
        self.flag.store(true, Ordering::Release);
        Ok(provider)
    }
    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        self.inner.begin(generation)
    }
    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        self.inner.next()
    }
    fn tool_result(&mut self, id: &str, response: &Json) -> Result<(), Failure> {
        self.inner.tool_result(id, response)
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        self.inner.cancel()
    }
}

#[test]
fn revoked_authentication_rejects_start_before_provider_and_during_start_race() {
    let jobs = jobs();
    let revoked =
        Scope::for_session("alice", "revoked", Arc::new(AtomicBool::new(true)), deadline(), "editor")
            .unwrap();
    let mut transport = TestTransport::events(Vec::new());
    assert_eq!(
        jobs.start(&revoked, start(), &mut transport).unwrap_err().kind,
        FailureKind::Reauthentication
    );
    assert_eq!(transport.authorizations, 0);
    let flag = Arc::new(AtomicBool::new(false));
    let owner = Scope::for_session("alice", "racing", flag.clone(), deadline(), "editor").unwrap();
    let mut transport = RevokeDuringAuthorization { flag, inner: TestTransport::events(Vec::new()) };
    assert_eq!(jobs.start(&owner, start(), &mut transport).unwrap_err().kind, FailureKind::Reauthentication);
    assert_eq!(transport.inner.authorizations, 1);
    assert!(!transport.inner.begun);
    assert!(jobs.inner.lock().unwrap().is_empty());
}

#[test]
fn auth_revocation_during_provider_wait_discards_late_output_and_reclaims_after_exit() {
    let jobs = jobs();
    let flag = Arc::new(AtomicBool::new(false));
    let owner = Scope::for_session("alice", "device", flag.clone(), deadline(), "editor").unwrap();
    let mut access = TestTransport::events(Vec::new());
    let queued = jobs.start(&owner, start(), &mut access).unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let runner = jobs.clone();
    let runner_owner = owner.clone();
    let id = queued.id.clone();
    let worker = std::thread::spawn(move || {
        let mut transport = BlockingTransport {
            entered: entered_tx,
            release: release_rx,
            inner: TestTransport::events(Vec::new()),
        };
        let status = runner.run(&runner_owner, &id, "live-human-17", &mut transport).unwrap();
        assert_eq!(transport.inner.cancel_count, 1);
        status
    });
    entered_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    flag.store(true, Ordering::Release);
    jobs.cancel_session("alice", "device").unwrap();
    assert_eq!(jobs.inner.lock().unwrap().len(), 1, "blocked worker still owns its slot");
    release_tx.send(()).unwrap();
    let status = worker.join().unwrap();
    assert_eq!(status.phase, Phase::Cancelled);
    assert!(status.proposal.is_none());
    assert!(jobs.inner.lock().unwrap().is_empty());
}

#[test]
fn expiry_clears_completed_proposal_and_repeated_session_revoke_does_not_exhaust_capacity() {
    let jobs = jobs();
    let flag = Arc::new(AtomicBool::new(false));
    let owner = Scope::for_session("alice", "expired", flag.clone(), deadline(), "editor").unwrap();
    let mut transport = TestTransport::events(vec![apply("2", text("After")), ProviderEvent::Completed]);
    let job = jobs.start(&owner, start(), &mut transport).unwrap();
    assert_eq!(jobs.run(&owner, &job.id, "live-human-17", &mut transport).unwrap().phase, Phase::Completed);
    flag.store(true, Ordering::Release);
    let status = jobs.status(&owner, &job.id, "live-human-17").unwrap();
    assert_eq!(status.phase, Phase::Cancelled);
    assert!(status.proposal.is_none());
    for index in 0..16 {
        let id = format!("session-{index}");
        let flag = Arc::new(AtomicBool::new(false));
        let scope = Scope::for_session("alice", &id, flag.clone(), deadline(), "editor").unwrap();
        let mut access = TestTransport::events(Vec::new());
        jobs.start(&scope, start(), &mut access).unwrap();
        assert_eq!(jobs.inner.lock().unwrap().len(), 1, "start prunes old inactive expiry entries");
        flag.store(true, Ordering::Release);
        if index % 2 == 0 {
            jobs.cancel_session("alice", &id).unwrap();
        }
    }
    let last =
        Scope::for_session("alice", "last", Arc::new(AtomicBool::new(false)), deadline(), "editor").unwrap();
    jobs.start(&last, start(), &mut TestTransport::events(Vec::new())).unwrap();
    assert_eq!(jobs.inner.lock().unwrap().len(), 1);
}

#[test]
fn provider_generation_observes_authentication_cancellation_without_job_polling() {
    let snapshot = Json::Null;
    let flag = Arc::new(AtomicBool::new(false));
    let generation = Generation {
        account: "alice",
        connection: "connection",
        model: "selected-model",
        prompt: "request",
        snapshot: &snapshot,
        scope: desen_agent::context::scope(desen_core::authoring::ScopeMode::Existing, Vec::new()).unwrap(),
        authoring_revision: "actual-revision",
        cancelled: Arc::new(AtomicBool::new(false)),
        auth_cancelled: flag.clone(),
        auth_deadline: deadline(),
        editor_lease: EditorLease::new(deadline()),
    };
    assert!(!generation.is_cancelled());
    flag.store(true, Ordering::Release);
    assert!(generation.is_cancelled());
}

#[test]
fn typed_app_command_expansion_is_charged_before_a_proposal_can_complete() {
    let jobs = Jobs::new(Limits { jobs: 1, jobs_per_scope: 1, steps: 4, bytes: 64 << 10 }).unwrap();
    let owner = scope("alice", "editor");
    let mut commands = vec![object(vec![("op", text("select"))]); 1000];
    commands.push(object(vec![
        ("op", text("set")),
        ("target", text("pages/home.dsn#home/label@content.text.value")),
        ("value", text("After")),
    ]));
    assert!(Json::Array(commands.clone()).to_text().len() < 64 << 10);
    let mut transport = TestTransport::events(vec![
        ProviderEvent::ToolCall {
            id: "large-batch".into(),
            request: object(vec![
                ("api", Json::Number(1.0)),
                ("method", text("apply")),
                ("expected_revision", text("2")),
                ("commands", Json::Array(commands)),
            ]),
        },
        ProviderEvent::Completed,
    ]);
    let queued = jobs.start(&owner, start(), &mut transport).unwrap();
    let status = jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap();
    assert_eq!(status.phase, Phase::Failed, "{status:#?}");
    assert_eq!(status.failure.unwrap().kind, FailureKind::ResourceLimit);
    assert!(status.proposal.is_none());
    assert_eq!(transport.cancel_count, 1);
}

struct BlockingAuthorization {
    entered: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
    inner: TestTransport,
}
impl Transport for BlockingAuthorization {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure> {
        self.entered.send(()).unwrap();
        self.release.recv().unwrap();
        self.inner.authorize(account, connection, model)
    }
    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        self.inner.begin(generation)
    }
    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        self.inner.next()
    }
    fn tool_result(&mut self, id: &str, response: &Json) -> Result<(), Failure> {
        self.inner.tool_result(id, response)
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        self.inner.cancel()
    }
}

#[test]
fn pending_authorization_reserves_capacity_until_logout_race_has_unwound() {
    let jobs = Jobs::new(Limits { jobs: 1, jobs_per_scope: 1, steps: 4, bytes: 2 << 20 }).unwrap();
    let owner = scope("alice", "editor");
    let runner = jobs.clone();
    let runner_owner = owner.clone();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut transport = BlockingAuthorization {
            entered: entered_tx,
            release: release_rx,
            inner: TestTransport::events(Vec::new()),
        };
        runner.start(&runner_owner, start(), &mut transport)
    });
    entered_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    let mut rejected = TestTransport::events(Vec::new());
    assert_eq!(jobs.start(&owner, start(), &mut rejected).unwrap_err().kind, FailureKind::ResourceLimit);
    assert_eq!(rejected.authorizations, 0, "full queues reject before provider I/O");
    owner.auth_cancelled.store(true, Ordering::Release);
    jobs.cancel_session("alice", "test-session").unwrap();
    assert_eq!(jobs.inner.lock().unwrap().len(), 1, "authorization still owns its reserved slot");
    let next =
        Scope::for_session("alice", "new-session", Arc::new(AtomicBool::new(false)), deadline(), "editor")
            .unwrap();
    assert_eq!(jobs.start(&next, start(), &mut rejected).unwrap_err().kind, FailureKind::ResourceLimit);
    assert_eq!(rejected.authorizations, 0);
    release_tx.send(()).unwrap();
    assert_eq!(worker.join().unwrap().unwrap_err().kind, FailureKind::Reauthentication);
    assert!(jobs.inner.lock().unwrap().is_empty());
    jobs.start(&next, start(), &mut rejected).unwrap();
    assert_eq!(rejected.authorizations, 1);
}

#[test]
fn failed_document_open_releases_its_admission_slot() {
    let jobs = Jobs::new(Limits { jobs: 1, jobs_per_scope: 1, steps: 4, bytes: 2 << 20 }).unwrap();
    let owner = scope("alice", "editor");
    let mut request = start();
    request.files = object(vec![("package.dsn", text("broken\n"))]);
    let mut transport = TestTransport::events(Vec::new());
    assert_eq!(jobs.start(&owner, request, &mut transport).unwrap_err().kind, FailureKind::InvalidProposal);
    assert!(jobs.inner.lock().unwrap().is_empty());
    jobs.start(&owner, start(), &mut transport).unwrap();
}

#[test]
fn actual_auth_deadline_stops_jobs_and_provider_generation_without_a_poll_or_flag_change() {
    let expired = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(1)).unwrap();
    let flag = Arc::new(AtomicBool::new(false));
    let owner = Scope::for_session("alice", "expired", flag.clone(), expired, "editor").unwrap();
    let mut transport = TestTransport::events(Vec::new());
    assert_eq!(
        jobs().start(&owner, start(), &mut transport).unwrap_err().kind,
        FailureKind::Reauthentication
    );
    assert_eq!(transport.authorizations, 0);
    assert!(!flag.load(Ordering::Acquire));
    let generation = Generation {
        account: "alice",
        connection: "connection",
        model: "selected-model",
        prompt: "request",
        snapshot: &Json::Null,
        scope: desen_agent::context::scope(desen_core::authoring::ScopeMode::Existing, Vec::new()).unwrap(),
        authoring_revision: "actual-revision",
        cancelled: Arc::new(AtomicBool::new(false)),
        auth_cancelled: flag,
        auth_deadline: expired,
        editor_lease: EditorLease::new(deadline()),
    };
    assert!(generation.is_cancelled());
}

#[test]
fn closing_an_editor_defers_reclamation_until_its_blocked_worker_exits() {
    let jobs = Jobs::new(Limits { jobs: 1, jobs_per_scope: 1, steps: 4, bytes: 2 << 20 }).unwrap();
    let owner = scope("alice", "editor");
    let mut access = TestTransport::events(Vec::new());
    let queued = jobs.start(&owner, start(), &mut access).unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let runner = jobs.clone();
    let runner_owner = owner.clone();
    let id = queued.id.clone();
    let worker = std::thread::spawn(move || {
        let mut transport = BlockingTransport {
            entered: entered_tx,
            release: release_rx,
            inner: TestTransport::events(Vec::new()),
        };
        let result = runner.run(&runner_owner, &id, "live-human-17", &mut transport).unwrap();
        assert_eq!(transport.inner.cancel_count, 1);
        result
    });
    entered_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    owner.lease.set_deadline(std::time::Instant::now());
    jobs.cancel_editor(&owner).unwrap();
    assert_eq!(jobs.inner.lock().unwrap().len(), 1);
    let next = scope("alice", "next-editor");
    assert_eq!(jobs.start(&next, start(), &mut access).unwrap_err().kind, FailureKind::ResourceLimit);
    release_tx.send(()).unwrap();
    let terminal = worker.join().unwrap();
    assert_eq!(terminal.phase, Phase::Cancelled);
    assert!(terminal.proposal.is_none());
    assert!(jobs.inner.lock().unwrap().is_empty());
    jobs.start(&next, start(), &mut access).unwrap();
}

struct PanickingTransport {
    entered: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
    inner: TestTransport,
}

impl Transport for PanickingTransport {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure> {
        self.inner.authorize(account, connection, model)
    }
    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        self.inner.begin(generation)
    }
    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        self.entered.send(()).unwrap();
        self.release.recv().unwrap();
        panic!("test provider worker panic")
    }
    fn tool_result(&mut self, id: &str, response: &Json) -> Result<(), Failure> {
        self.inner.tool_result(id, response)
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        self.inner.cancel()
    }
}

#[test]
fn a_provider_worker_panic_keeps_its_failure_and_close_releases_the_retained_slot() {
    for close_while_running in [false, true] {
        let jobs = Jobs::new(Limits { jobs: 1, jobs_per_scope: 1, steps: 4, bytes: 2 << 20 }).unwrap();
        let owner = scope("alice", "editor");
        let mut access = TestTransport::events(Vec::new());
        let queued = jobs.start(&owner, start(), &mut access).unwrap();
        let runner = jobs.clone();
        let runner_owner = owner.clone();
        let id = queued.id.clone();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut transport = PanickingTransport {
                entered: entered_tx,
                release: release_rx,
                inner: TestTransport::events(Vec::new()),
            };
            runner.run(&runner_owner, &id, "live-human-17", &mut transport)
        });
        entered_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        if close_while_running {
            jobs.cancel_editor(&owner).unwrap();
            assert_eq!(jobs.inner.lock().unwrap().len(), 1);
        }
        release_tx.send(()).unwrap();
        assert!(worker.join().is_err(), "the worker panic must remain a panic");
        if !close_while_running {
            let failed = jobs.status(&owner, &queued.id, "live-human-17").unwrap();
            assert_eq!(failed.phase, Phase::Failed);
            assert_eq!(failed.failure.unwrap().kind, FailureKind::Unavailable);
            assert!(failed.proposal.is_none());
            jobs.cancel_editor(&owner).unwrap();
        }
        assert!(jobs.inner.lock().unwrap().is_empty());
        jobs.start(&scope("alice", "next-editor"), start(), &mut access).unwrap();
    }
}

#[test]
fn a_runnable_changed_proposal_with_a_blocking_review_finding_is_not_accepted() {
    // Each case leaves a runnable document that differs from the opened one,
    // which the old "runnable and changed" rule accepted. Acceptance is check
    // runnable and a review without a blocking finding (plan A).
    let spread = object(vec![
        ("op", text("set")),
        ("target", text("pages/home.dsn#home/label@structure.spread")),
        ("value", object(vec![("$desen", text("{ appearance.fill.color: #FFFFFF }"))])),
    ]);
    let unnamed = object(vec![
        ("op", text("add")),
        ("placement", object(vec![("at", text("inside")), ("target", text("pages/home.dsn#home"))])),
    ]);
    for (case, command) in [("literal-spread", spread), ("unnamed-add", unnamed)] {
        let jobs = jobs();
        let owner = scope("alice", "editor");
        let mut transport = TestTransport::events(vec![
            ProviderEvent::ToolCall {
                id: format!("edit-{case}"),
                request: object(vec![
                    ("api", Json::Number(1.0)),
                    ("method", text("apply")),
                    ("expected_revision", text("2")),
                    ("commands", Json::Array(vec![command])),
                ]),
            },
            ProviderEvent::Completed,
        ]);
        let queued = jobs.start(&owner, start(), &mut transport).unwrap();
        let status = jobs.run(&owner, &queued.id, "live-human-17", &mut transport).unwrap();
        if case == "literal-spread" {
            // The session accepts it: only acceptance may refuse it.
            assert_eq!(transport.results[0].get("ok"), Some(&Json::Bool(true)), "{case}");
        }
        assert_eq!(status.phase, Phase::Failed, "{case}: {status:?}");
        assert_eq!(status.failure.unwrap().kind, FailureKind::InvalidProposal, "{case}");
        assert!(status.proposal.is_none(), "{case}");
    }
}
