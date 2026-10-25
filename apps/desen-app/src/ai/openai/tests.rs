//! All identities, private signing keys, network replies and accounts here are
//! isolated fixtures. No live provider is called by these tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::VecDeque;
use std::io::{Cursor, Read};
use std::sync::{atomic::AtomicU64, mpsc};

use openidconnect::core::{
    CoreIdToken, CoreIdTokenClaims, CoreJsonWebKeySet, CoreJwsSigningAlgorithm, CoreRsaPrivateSigningKey,
};
use openidconnect::{
    AccessToken, Audience, EmptyAdditionalClaims, EndUserEmail, IssuerUrl, JsonWebKeyId, PrivateSigningKey,
    StandardClaims, SubjectIdentifier,
};

use super::*;
use crate::ai::{Generation, ProviderEvent};

const OWNER: &str = "0123456789abcdef0123456789abcdef";
const CLIENT: &str = "oaiapp_fixture";
const CALLBACK: &str = "http://127.0.0.1:8000/app/v1/ai/auth/chatgpt/callback";
const ACCESS: &str = "fixture-access-token";
const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
static NEXT: AtomicU64 = AtomicU64::new(1);

fn key() -> CoreRsaPrivateSigningKey {
    CoreRsaPrivateSigningKey::from_pem(
        include_str!("test-key.pem"),
        Some(JsonWebKeyId::new("test-key".into())),
    )
    .unwrap()
}
fn keys() -> CoreJsonWebKeySet {
    CoreJsonWebKeySet::new(vec![key().as_verification_key()])
}
fn signed(
    client: &str,
    nonce: &str,
    issuer: &str,
    subject: &str,
    expires: SystemTime,
    access: &str,
) -> String {
    let claims = CoreIdTokenClaims::new(
        IssuerUrl::new(issuer.into()).unwrap(),
        vec![Audience::new(client.into())],
        expires.into(),
        SystemTime::now().into(),
        StandardClaims::new(SubjectIdentifier::new(subject.into())),
        EmptyAdditionalClaims {},
    )
    .set_nonce(Some(Nonce::new(nonce.into())))
    .set_email(Some(EndUserEmail::new("fixture@example.test".into())));
    CoreIdToken::new(
        claims,
        &key(),
        CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
        Some(&AccessToken::new(access.into())),
        None,
    )
    .unwrap()
    .to_string()
}

struct Block {
    entered: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
}
#[derive(Default)]
struct Script {
    nonce: Mutex<String>,
    scopes: Mutex<Option<String>>,
    subject: Mutex<Option<String>>,
    calls: Mutex<Vec<network::Request>>,
    streams: Mutex<VecDeque<String>>,
    stream_request_id: Mutex<Option<String>>,
    stream_content_type: Mutex<Option<String>>,
    stream_content_type_state: Mutex<Option<network::ContentTypeState>>,
    stream_body: Mutex<Option<Box<dyn Read + Send>>>,
    block: Mutex<Option<Block>>,
    fail_token: AtomicBool,
}
impl Network for Script {
    fn send(&self, request: Request) -> Result<network::Response, Failure> {
        let url = request.url.clone();
        let refreshing = request.form.as_ref().is_some_and(|form| {
            form.iter().any(|(key, value)| key == "grant_type" && value == "refresh_token")
        });
        if url == network::TOKEN {
            let block = self.block.lock().unwrap().take();
            if let Some(block) = block {
                block.entered.send(()).unwrap();
                block.release.recv().unwrap();
            }
            if self.fail_token.swap(false, Ordering::AcqRel) {
                return Err(fail(FailureKind::Network));
            }
        }
        let (content_type, body) = match url.as_str() {
            network::DISCOVERY => (
                "application/json",
                object(vec![
                    ("issuer", text(network::ISSUER)),
                    ("authorization_endpoint", text(network::AUTHORIZE)),
                    ("token_endpoint", text(network::TOKEN)),
                    ("jwks_uri", text(network::JWKS)),
                    ("revocation_endpoint", text("https://auth.openai.com/api/accounts/oauth/revoke")),
                ])
                .to_text(),
            ),
            network::JWKS => ("application/json", include_str!("test-jwks.json").into()),
            network::TOKEN => {
                let nonce = self.nonce.lock().unwrap().clone();
                let subject =
                    self.subject.lock().unwrap().clone().unwrap_or_else(|| "fixture-subject".into());
                let scopes = self.scopes.lock().unwrap().clone().unwrap_or_else(|| SCOPES.into());
                let token = signed(
                    CLIENT,
                    &nonce,
                    network::ISSUER,
                    &subject,
                    SystemTime::now() + Duration::from_secs(3600),
                    ACCESS,
                );
                (
                    "application/json",
                    object(vec![
                        ("access_token", text(ACCESS)),
                        (
                            "refresh_token",
                            text(if refreshing { "rotated-fixture-refresh" } else { "fixture-refresh" }),
                        ),
                        ("id_token", text(&token)),
                        ("token_type", text("Bearer")),
                        ("scope", text(&scopes)),
                        ("expires_in", number(3600)),
                    ])
                    .to_text(),
                )
            }
            network::MODELS => (
                "application/json",
                object(vec![(
                    "models",
                    Json::Array(vec![
                        object(vec![
                            ("slug", text("hidden-model")),
                            ("display_name", text("Hidden")),
                            ("visibility", text("hidden")),
                        ]),
                        object(vec![
                            ("slug", text("listed-model")),
                            ("display_name", text("Listed model")),
                            ("visibility", text("list")),
                        ]),
                    ]),
                )])
                .to_text(),
            ),
            network::RESPONSES => (
                "text/event-stream",
                self.streams.lock().unwrap().pop_front().ok_or_else(|| fail(FailureKind::Network))?,
            ),
            "https://auth.openai.com/api/accounts/oauth/revoke" => ("application/json", String::new()),
            _ => return Err(fail(FailureKind::Permission)),
        };
        self.calls.lock().unwrap().push(request);
        let body: Box<dyn Read + Send> = if url == network::RESPONSES {
            self.stream_body
                .lock()
                .unwrap()
                .take()
                .unwrap_or_else(|| Box::new(Cursor::new(body.into_bytes())))
        } else {
            Box::new(Cursor::new(body.into_bytes()))
        };
        let content_type = if url == network::RESPONSES {
            self.stream_content_type.lock().unwrap().clone().unwrap_or_else(|| content_type.into())
        } else {
            content_type.into()
        };
        let default_state = if content_type.is_empty() {
            network::ContentTypeState::Absent
        } else {
            network::ContentTypeState::Present
        };
        let content_type_state = if url == network::RESPONSES {
            self.stream_content_type_state.lock().unwrap().take().unwrap_or(default_state)
        } else {
            default_state
        };
        Ok(network::Response {
            status: 200,
            request_id: if url == network::RESPONSES {
                self.stream_request_id.lock().unwrap().clone()
            } else {
                None
            },
            content_type,
            content_type_state,
            body,
        })
    }
}

struct Fixture {
    adapter: ChatGpt,
    script: Arc<Script>,
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        Self::with_limits(limits())
    }
    fn with_limits(limits: Limits) -> Self {
        let root = std::env::temp_dir().join(format!(
            "desen-siwc-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let script = Arc::new(Script::default());
        let mut config = config(root.clone());
        config.limits = limits;
        let adapter = ChatGpt::with_network(config, script.clone()).unwrap();
        Self { adapter, script, root }
    }
    fn begin(&self) -> Login {
        let login = self.adapter.begin_login(context(), Provider::ChatGpt).unwrap();
        let url = openidconnect::url::Url::parse(login.authorization_url.as_ref().unwrap()).unwrap();
        let nonce = url.query_pairs().find(|(key, _)| key == "nonce").unwrap().1.into_owned();
        *self.script.nonce.lock().unwrap() = nonce;
        login
    }
    fn callback(&self, login: &Login) -> String {
        let url = openidconnect::url::Url::parse(login.authorization_url.as_ref().unwrap()).unwrap();
        let state = url.query_pairs().find(|(key, _)| key == "state").unwrap().1.into_owned();
        openidconnect::url::form_urlencoded::Serializer::new(String::new())
            .append_pair("state", &state)
            .append_pair("code", "fixture-code")
            .append_pair("client_id", CLIENT)
            .finish()
    }
    fn connected(&self) -> String {
        let login = self.begin();
        self.adapter.complete_login(&self.callback(&login)).unwrap();
        self.adapter.login_status(&context(), &login.id).unwrap().connection.unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
fn limits() -> Limits {
    Limits {
        attempts: 2,
        connections: 1,
        login_lifetime: Duration::from_secs(60),
        connect_timeout: Duration::from_secs(1),
        request_timeout: Duration::from_secs(5),
        body_bytes: 2 << 20,
        stream_bytes: 4 << 20,
        output_items: 100,
    }
}
fn config(root: PathBuf) -> Config {
    Config { root, owner: OWNER.into(), redirect_uri: CALLBACK.into(), limits: limits() }
}
fn context() -> AuthContext {
    AuthContext {
        account: OWNER.into(),
        session: "fixture-session".into(),
        cancelled: Arc::new(AtomicBool::new(false)),
        deadline: Instant::now() + Duration::from_secs(90),
    }
}

#[test]
fn public_client_verifies_signature_nonce_issuer_audience_expiry_and_access_hash() {
    let expires = SystemTime::now() + Duration::from_secs(3600);
    let token = signed(CLIENT, "nonce", network::ISSUER, "subject", expires, ACCESS);
    assert_eq!(identity::verify(&token, ACCESS, CLIENT, "nonce", false, keys()).unwrap().subject, "subject");
    for (token, access, client, nonce) in [
        (token.clone(), ACCESS, CLIENT, "wrong"),
        (token.clone(), ACCESS, "other-client", "nonce"),
        (token.clone(), "different-access", CLIENT, "nonce"),
        (
            signed(CLIENT, "nonce", "https://wrong.example", "subject", expires, ACCESS),
            ACCESS,
            CLIENT,
            "nonce",
        ),
        (
            signed(
                CLIENT,
                "nonce",
                network::ISSUER,
                "subject",
                SystemTime::now() - Duration::from_secs(30),
                ACCESS,
            ),
            ACCESS,
            CLIENT,
            "nonce",
        ),
    ] {
        assert!(identity::verify(&token, access, client, nonce, false, keys()).is_err());
    }
    let mut altered = token.into_bytes();
    let at = altered.len() - 10;
    altered[at] = if altered[at] == b'A' { b'B' } else { b'A' };
    assert!(
        identity::verify(&String::from_utf8(altered).unwrap(), ACCESS, CLIENT, "nonce", false, keys())
            .is_err()
    );
}

#[test]
fn callback_is_single_use_owned_and_reauthorization_cannot_replace_another_identity() {
    let fixture = Fixture::new();
    let login = fixture.begin();
    assert!(valid_id(&login.id));
    let public = login.authorization_url.as_ref().unwrap();
    assert!(!public.contains("id_token_hint"));
    let query = fixture.callback(&login);
    fixture.adapter.complete_login(&query).unwrap();
    let connected = fixture.adapter.login_status(&context(), &login.id).unwrap();
    assert_eq!(connected.phase, LoginPhase::Connected);
    assert!(fixture.adapter.complete_login(&query).is_err());
    let mut other = context();
    other.session = "different-device".into();
    assert_eq!(fixture.adapter.login_status(&other, &login.id).err().unwrap().kind, FailureKind::Missing);
    let catalogs = fixture.adapter.connections(OWNER).unwrap();
    assert_eq!(catalogs[0].models.len(), 1);
    assert_eq!(catalogs[0].models[0].id, "listed-model");
    let reauth = fixture.begin();
    assert!(reauth.authorization_url.as_ref().unwrap().contains(CLIENT));
    assert!(!reauth.authorization_url.as_ref().unwrap().contains("dynamic_agent_client"));
    assert!(!reauth.authorization_url.as_ref().unwrap().contains("prompt=consent"));
    *fixture.script.subject.lock().unwrap() = Some("different-subject".into());
    assert_eq!(
        fixture.adapter.complete_login(&fixture.callback(&reauth)).err().unwrap().kind,
        FailureKind::Permission
    );
    assert_eq!(fixture.adapter.0.store.registration().unwrap().unwrap().subject, "fixture-subject");
}

#[test]
fn denied_direct_scope_keeps_verified_sign_in_without_enabling_model_use() {
    let fixture = Fixture::new();
    *fixture.script.scopes.lock().unwrap() = Some("openid profile email".into());
    let id = fixture.connected();
    assert!(fixture.adapter.connections(OWNER).unwrap()[0].models.is_empty());
    assert_eq!(fixture.adapter.access(&id).err().unwrap().kind, FailureKind::Permission);
    assert!(
        fixture
            .script
            .calls
            .lock()
            .unwrap()
            .iter()
            .all(|request| request.url != network::MODELS && request.url != network::RESPONSES)
    );
    let retry = fixture.begin();
    let url = openidconnect::url::Url::parse(retry.authorization_url.as_ref().unwrap()).unwrap();
    assert_eq!(url.query_pairs().find(|(key, _)| key == "prompt").unwrap().1, "consent");
}

#[test]
fn another_device_begin_preserves_an_unpolled_terminal_login_with_bounded_admission() {
    let fixture = Fixture::new();
    let first = fixture.begin();
    fixture.adapter.complete_login(&fixture.callback(&first)).unwrap();
    let mut device = context();
    device.session = "another-device".into();
    let next = fixture.adapter.begin_login(device.clone(), Provider::ChatGpt).unwrap();
    assert_eq!(
        fixture.adapter.begin_login(context(), Provider::ChatGpt).err().unwrap().kind,
        FailureKind::ResourceLimit
    );
    assert_eq!(fixture.adapter.login_status(&context(), &first.id).unwrap().phase, LoginPhase::Connected);
    fixture.adapter.cancel_login(&device, &next.id).unwrap();
    let fresh = fixture.begin();
    assert_ne!(first.id, fresh.id);
    assert_ne!(next.id, fresh.id);
}

#[test]
fn callback_query_rejects_duplicate_decoded_fields_and_malformed_state() {
    for query in [
        "code=a&state=x&st%61te=y",
        "code=a&state=%xx",
        "code=a&state=%ff",
        "code=a&error=no&state=x",
        "code=a&state=",
        "code=a&state=x&iss=https://other.example",
    ] {
        assert!(identity::query(query, 4096).is_err(), "{query}");
    }
}

#[test]
fn an_interrupted_first_exchange_retains_only_the_issued_client_for_the_next_attempt() {
    let fixture = Fixture::new();
    let first = fixture.begin();
    fixture.script.fail_token.store(true, Ordering::Release);
    assert_eq!(
        fixture.adapter.complete_login(&fixture.callback(&first)).err().unwrap().kind,
        FailureKind::Network
    );
    assert!(fixture.adapter.0.store.registration().unwrap().is_none());
    let bytes = crate::storage::read(&fixture.root.join("issued-client.json"), limits().body_bytes).unwrap();
    let pending = parse(&bytes).unwrap();
    assert_eq!(text_at(&pending, "client").unwrap(), CLIENT);
    assert!(pending.get("subject").is_none());
    assert!(pending.get("tokens").is_none());
    let next = fixture.begin();
    let url = openidconnect::url::Url::parse(next.authorization_url.as_ref().unwrap()).unwrap();
    assert_eq!(url.query_pairs().find(|(key, _)| key == "client_id").unwrap().1, CLIENT);
    fixture.adapter.complete_login(&fixture.callback(&next)).unwrap();
    assert_eq!(fixture.adapter.login_status(&context(), &next.id).unwrap().phase, LoginPhase::Connected);
}

#[test]
fn cancel_between_credential_commit_and_public_completion_clears_that_exact_generation() {
    let fixture = Fixture::new();
    let login = fixture.begin();
    let query = fixture.callback(&login);
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *fixture.script.block.lock().unwrap() = Some(Block { entered: entered_tx, release: release_rx });
    let adapter = fixture.adapter.clone();
    let worker = std::thread::spawn(move || adapter.complete_login(&query));
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    // Holding only the attempt metadata prevents its final Connected transition;
    // token exchange and disk commit must still proceed outside this mutex.
    let attempts = fixture.adapter.0.attempts.lock().unwrap();
    release_tx.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while fixture.adapter.0.store.registration().unwrap().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    attempts.get(&login.id).unwrap().cancelled.store(true, Ordering::Release);
    drop(attempts);
    assert!(worker.join().unwrap().is_err());
    assert!(fixture.adapter.0.store.registration().unwrap().unwrap().tokens.is_none());
    assert_eq!(fixture.adapter.login_status(&context(), &login.id).unwrap().phase, LoginPhase::Cancelled);
}

#[test]
fn a_nonrenewable_token_set_roundtrips_without_inventing_offline_permission() {
    let fixture = Fixture::new();
    fixture.connected();
    {
        let mut state = fixture.adapter.0.store.state.lock().unwrap();
        state.registration.as_mut().unwrap().tokens.as_mut().unwrap().refresh.clear();
    }
    fixture.adapter.0.store.persist().unwrap();
    let bytes = crate::storage::read(&fixture.root.join("connection.json"), limits().body_bytes).unwrap();
    let record = store::decode(&parse(&bytes).unwrap()).unwrap();
    assert!(record.tokens.unwrap().refresh.is_empty());
}

#[test]
fn logout_during_exchange_cannot_install_tokens_or_resurrect_a_cancelled_attempt() {
    let fixture = Fixture::new();
    let auth = context();
    let login = fixture.adapter.begin_login(auth.clone(), Provider::ChatGpt).unwrap();
    let url = openidconnect::url::Url::parse(login.authorization_url.as_ref().unwrap()).unwrap();
    *fixture.script.nonce.lock().unwrap() =
        url.query_pairs().find(|(key, _)| key == "nonce").unwrap().1.into_owned();
    let query = fixture.callback(&login);
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *fixture.script.block.lock().unwrap() = Some(Block { entered: entered_tx, release: release_rx });
    let adapter = fixture.adapter.clone();
    let worker = std::thread::spawn(move || adapter.complete_login(&query));
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    auth.cancelled.store(true, Ordering::Release);
    assert!(fixture.adapter.begin_login(auth, Provider::ChatGpt).is_err());
    release_tx.send(()).unwrap();
    assert!(worker.join().unwrap().is_err());
    assert!(fixture.adapter.0.store.registration().unwrap().is_none());
    assert_eq!(fixture.adapter.login_status(&context(), &login.id).unwrap().phase, LoginPhase::Cancelled);
}

#[test]
fn refresh_rotation_cannot_overwrite_concurrent_disconnect_and_registration_survives_restart() {
    let fixture = Fixture::new();
    let id = fixture.connected();
    {
        let mut state = fixture.adapter.0.store.state.lock().unwrap();
        state.registration.as_mut().unwrap().tokens.as_mut().unwrap().expires = 0;
    }
    fixture.adapter.0.store.persist().unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *fixture.script.block.lock().unwrap() = Some(Block { entered: entered_tx, release: release_rx });
    let adapter = fixture.adapter.clone();
    let connection = id.clone();
    let worker = std::thread::spawn(move || adapter.access(&connection).map(|_| ()));
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let result = fixture.adapter.disconnect(OWNER, &id).unwrap();
    assert!(result.remote_confirmed);
    release_tx.send(()).unwrap();
    assert!(worker.join().unwrap().is_err());
    assert!(fixture.adapter.0.store.registration().unwrap().unwrap().tokens.is_none());
    let saved = crate::storage::read(&fixture.root.join("connection.json"), limits().body_bytes).unwrap();
    let record = parse(&saved).unwrap();
    assert_eq!(record.get("tokens"), Some(&Json::Null));
    assert_eq!(text_at(&record, "client").unwrap(), CLIENT);
    assert!(!String::from_utf8(saved).unwrap().contains("rotated-fixture-refresh"));
}

struct Chunks(Cursor<Vec<u8>>);
impl Read for Chunks {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let len = out.len().min(1);
        self.0.read(&mut out[..len])
    }
}
#[test]
fn sse_preserves_chunked_utf8_and_multiline_data_and_rejects_truncation_and_flood() {
    let input = ": keepalive\r\ndata: {\r\ndata: \"type\":\"response.completed\",\"label\":\"ç\"}\r\n\r\n";
    let mut sse = responses::Sse::new(Box::new(Chunks(Cursor::new(input.as_bytes().to_vec()))));
    assert_eq!(text_at(&sse.next(4096, 4096).unwrap(), "label").unwrap(), "ç");
    for input in ["data: {}", "data: [DONE]\n\n", "data: {\"type\":\"response.completed\"}\n"] {
        assert!(
            responses::Sse::new(Box::new(Cursor::new(input.as_bytes().to_vec()))).next(4096, 4096).is_err()
        );
    }
    assert_eq!(
        responses::Sse::new(Box::new(Cursor::new(vec![b'x'; 4096]))).next(10, 4096).err().unwrap().kind,
        FailureKind::ResourceLimit
    );
}

fn terminal(output: Vec<Json>) -> String {
    format!(
        "data: {}\n\n",
        object(vec![
            ("type", text("response.completed")),
            ("response", object(vec![("status", text("completed")), ("output", Json::Array(output))]))
        ])
        .to_text()
    )
}

struct Bytewise(Cursor<Vec<u8>>);
impl Read for Bytewise {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = buffer.len().min(1);
        self.0.read(&mut buffer[..count])
    }
}

#[test]
fn missing_content_type_stream_replays_fragmented_prefix_through_complete_tool_rounds() {
    let request = object(vec![("api", number(1)), ("method", text("inspect"))]);
    let input = request.to_text();
    let call = object(vec![
        ("type", text("custom_tool_call")),
        ("namespace", text("desen")),
        ("name", text("desen_authoring")),
        ("call_id", text("sniff-call")),
        ("input", text(&input)),
    ]);
    for prefix in
        ["", "\n\r\n", ": heartbeat\n", "event: response.completed\n", "id: fixture\nretry: 1\n", "\u{feff}"]
    {
        for overflow in [false, true] {
            let first = format!("{prefix}{}", terminal(vec![call.clone()]));
            let second = terminal(Vec::new());
            let mut limits = limits();
            // Exact wire length: losing or counting the sniffed prefix twice fails.
            limits.stream_bytes = first.len() + second.len() - usize::from(overflow);
            let fixture = Fixture::with_limits(limits);
            let connection = fixture.connected();
            *fixture.script.stream_content_type.lock().unwrap() = Some(String::new());
            *fixture.script.stream_body.lock().unwrap() =
                Some(Box::new(Bytewise(Cursor::new(first.into_bytes()))));
            fixture.script.streams.lock().unwrap().extend([String::new(), second]);
            let mut transport = begin_stream(&fixture, &connection);
            let event = transport.next().unwrap().unwrap();
            let ProviderEvent::ToolCall { id, request: actual } = event else { panic!("tool event") };
            assert_eq!(id, "sniff-call");
            assert_eq!(actual, request);
            let reply = object(vec![("ok", Json::Bool(true))]);
            transport.tool_result(&id, &reply).unwrap();
            if overflow {
                assert_eq!(transport.next().unwrap_err().kind, FailureKind::ResourceLimit);
            } else {
                assert!(matches!(transport.next().unwrap(), Some(ProviderEvent::Completed)));
            }
            let requests = fixture.script.calls.lock().unwrap();
            let inference =
                requests.iter().filter(|request| request.url == network::RESPONSES).collect::<Vec<_>>();
            assert_eq!(inference.len(), 2);
            let Json::Array(input) = inference[1].json.as_ref().unwrap().get("input").unwrap() else {
                panic!("stateless input")
            };
            assert_eq!(input.get(1), Some(&call));
            let output = input.get(2).unwrap();
            assert_eq!(output.get("namespace"), None);
            assert_eq!(output.get("name"), None);
            assert_eq!(output.get("call_id"), Some(&text("sniff-call")));
            assert_eq!(output.get("output"), Some(&text(&reply.to_text())));
        }
    }
}

#[test]
fn missing_content_type_stream_bom_is_decoded_without_losing_the_first_event() {
    let input = format!("\u{feff}{}", terminal(Vec::new()));
    let mut sse = responses::Sse::new(Box::new(Bytewise(Cursor::new(input.as_bytes().to_vec()))));
    let event = sse.next(input.len(), input.len()).unwrap();
    assert_eq!(event.get("type"), Some(&text("response.completed")));
    assert_eq!(sse.bytes, input.len());
}

#[test]
fn real_adapter_uses_catalog_and_continues_stateless_tool_rounds_until_positive_completion() {
    let fixture = Fixture::new();
    let id = fixture.connected();
    let request = object(vec![("api", number(1)), ("method", text("inspect"))]);
    let input = request.to_text();
    fixture.script.streams.lock().unwrap().extend([
        terminal(vec![object(vec![
            ("type", text("custom_tool_call")),
            ("namespace", text("desen")),
            ("name", text("desen_authoring")),
            ("call_id", text("call-1")),
            ("input", text(&input)),
        ])]),
        terminal(Vec::new()),
    ]);
    let mut transport = fixture.adapter.transport(OWNER, &id).unwrap();
    assert_eq!(
        transport.authorize(OWNER, &id, "hidden-model").err().unwrap().kind,
        FailureKind::ModelUnavailable
    );
    transport.authorize(OWNER, &id, "listed-model").unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let snapshot = object(Vec::new());
    transport
        .begin(crate::ai::Generation {
            account: OWNER,
            connection: &id,
            model: "listed-model",
            prompt: "Make a design",
            snapshot: &snapshot,
            scope: desen_agent::context::scope(desen_core::authoring::ScopeMode::Existing, Vec::new())
                .unwrap(),
            authoring_revision: "1",
            cancelled: cancel.clone(),
            auth_cancelled: Arc::new(AtomicBool::new(false)),
            auth_deadline: Instant::now() + Duration::from_secs(30),
            editor_lease: crate::ai::EditorLease::new(Instant::now() + Duration::from_secs(30)),
        })
        .unwrap();
    let event = transport.next().unwrap().unwrap();
    let crate::ai::ProviderEvent::ToolCall { id, request: actual } = event else { panic!("tool event") };
    assert_eq!(actual, request);
    transport.tool_result(&id, &object(vec![("ok", Json::Bool(true))])).unwrap();
    assert!(matches!(transport.next().unwrap(), Some(crate::ai::ProviderEvent::Completed)));
    let requests = fixture.script.calls.lock().unwrap();
    let inference = requests.iter().filter(|request| request.url == network::RESPONSES).collect::<Vec<_>>();
    assert_eq!(inference.len(), 2);
    for request in inference {
        let body = request.json.as_ref().unwrap();
        assert_eq!(body.get("store"), Some(&Json::Bool(false)));
        assert_eq!(body.get("stream"), Some(&Json::Bool(true)));
    }
}

#[test]
fn initial_authoring_requires_a_tool_and_continuations_allow_completion() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let requests =
        ["capabilities", "inspect"].map(|method| object(vec![("api", number(1)), ("method", text(method))]));
    let calls = requests
        .iter()
        .enumerate()
        .map(|(index, request)| {
            object(vec![
                ("type", text("custom_tool_call")),
                ("namespace", text("desen")),
                ("name", text("desen_authoring")),
                ("call_id", text(&format!("required-call-{index}"))),
                ("input", text(&request.to_text())),
            ])
        })
        .collect::<Vec<_>>();
    let reply = object(vec![("ok", Json::Bool(true))]);
    // A fresh generation must require its own first call, regardless of earlier streams.
    for _ in 0..2 {
        fixture.script.streams.lock().unwrap().extend([
            terminal(vec![calls[0].clone()]),
            terminal(vec![calls[1].clone()]),
            terminal(Vec::new()),
        ]);
        let mut transport = begin_stream(&fixture, &connection);
        for (expected, call) in requests.iter().zip(&calls) {
            let Some(ProviderEvent::ToolCall { id, request }) = transport.next().unwrap() else {
                panic!("the provider's genuine authoring call must reach the worker")
            };
            assert_eq!(&request, expected);
            assert_eq!(Some(&text(&id)), call.get("call_id"));
            transport.tool_result(&id, &reply).unwrap();
        }
        assert!(matches!(transport.next().unwrap(), Some(ProviderEvent::Completed)));
    }
    let requests = fixture.script.calls.lock().unwrap();
    let inference = requests.iter().filter(|request| request.url == network::RESPONSES).collect::<Vec<_>>();
    assert_eq!(inference.len(), 6, "one initial request and two continuations per generation; no retry");
    for generation in inference.chunks_exact(3) {
        assert_eq!(generation[0].json.as_ref().unwrap().get("tool_choice"), Some(&text("required")));
        for request in &generation[1..] {
            assert_eq!(request.json.as_ref().unwrap().get("tool_choice"), Some(&text("auto")));
        }
        let Some(Json::Array(input)) = generation[2].json.as_ref().unwrap().get("input") else {
            panic!("stateless continuation input")
        };
        assert_eq!(input.len(), 5);
        for (index, call) in calls.iter().enumerate() {
            assert_eq!(input.get(1 + index * 2), Some(call));
            let output = input.get(2 + index * 2).unwrap();
            assert_eq!(output.get("type"), Some(&text("custom_tool_call_output")));
            assert_eq!(output.get("namespace"), None);
            assert_eq!(output.get("name"), None);
            assert_eq!(output.get("call_id"), call.get("call_id"));
            assert_eq!(output.get("output"), Some(&text(&reply.to_text())));
        }
    }
}

#[test]
fn streamed_tool_requests_reject_lossy_numeric_ids_before_the_worker_can_execute_them() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let snapshot = object(Vec::new());
    for id in ["1.0000000000000001", "1e0", "-0", "9007199254740992"] {
        let source = format!(
            "{{\"api\":1,\"id\":{id},\"method\":\"apply\",\"expected_revision\":\"1\",\"commands\":[]}}"
        );
        let input = source;
        fixture.script.streams.lock().unwrap().push_back(terminal(vec![object(vec![
            ("type", text("custom_tool_call")),
            ("namespace", text("desen")),
            ("name", text("desen_authoring")),
            ("call_id", text("unsafe-id")),
            ("input", text(&input)),
        ])]));
        let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
        transport.authorize(OWNER, &connection, "listed-model").unwrap();
        transport
            .begin(crate::ai::Generation {
                account: OWNER,
                connection: &connection,
                model: "listed-model",
                prompt: "Make a design",
                snapshot: &snapshot,
                scope: desen_agent::context::scope(desen_core::authoring::ScopeMode::Existing, Vec::new())
                    .unwrap(),
                authoring_revision: "1",
                cancelled: Arc::new(AtomicBool::new(false)),
                auth_cancelled: Arc::new(AtomicBool::new(false)),
                auth_deadline: Instant::now() + Duration::from_secs(30),
                editor_lease: crate::ai::EditorLease::new(Instant::now() + Duration::from_secs(30)),
            })
            .unwrap();
        assert_eq!(transport.next().err().unwrap().kind, FailureKind::InvalidProposal, "{id}");
    }
}

#[test]
fn private_store_locks_processes_preserves_large_token_sets_and_rejects_public_permissions() {
    let fixture = Fixture::new();
    fixture.connected();
    assert!(Store::open(&fixture.root, OWNER, limits().body_bytes).is_err());
    {
        let mut state = fixture.adapter.0.store.state.lock().unwrap();
        state.registration.as_mut().unwrap().tokens.as_mut().unwrap().access =
            "fixture-long-access".repeat(600);
    }
    fixture.adapter.0.store.persist().unwrap();
    let bytes = crate::storage::read(&fixture.root.join("connection.json"), limits().body_bytes).unwrap();
    assert!(bytes.len() > 4096);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(fixture.root.join("connection.json")).unwrap().permissions().mode() & 0o777,
            0o600
        );
        std::fs::set_permissions(
            fixture.root.join("connection.json"),
            std::fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        assert!(crate::storage::read(&fixture.root.join("connection.json"), limits().body_bytes).is_err());
    }
}

fn try_begin_stream(fixture: &Fixture, connection: &str) -> Result<Box<dyn Transport + Send>, Failure> {
    let mut transport = fixture.adapter.transport(OWNER, connection)?;
    transport.authorize(OWNER, connection, "listed-model")?;
    let snapshot = object(Vec::new());
    transport.begin(Generation {
        account: OWNER,
        connection,
        model: "listed-model",
        prompt: "Make a design",
        snapshot: &snapshot,
        scope: desen_agent::context::scope(desen_core::authoring::ScopeMode::Existing, Vec::new()).unwrap(),
        authoring_revision: "1",
        cancelled: Arc::new(AtomicBool::new(false)),
        auth_cancelled: Arc::new(AtomicBool::new(false)),
        auth_deadline: Instant::now() + Duration::from_secs(30),
        editor_lease: crate::ai::EditorLease::new(Instant::now() + Duration::from_secs(30)),
    })?;
    Ok(transport)
}

fn begin_stream(fixture: &Fixture, connection: &str) -> Box<dyn Transport + Send> {
    try_begin_stream(fixture, connection).unwrap()
}

fn event_stream(event: Json) -> String {
    format!("data: {}\n\n", event.to_text())
}

fn streamed_item(kind: &str, index: Json, item: Json) -> String {
    event_stream(object(vec![("type", text(kind)), ("output_index", index), ("item", item)]))
}

fn item_field(item: &Json, name: &str, value: Json) -> Json {
    let Json::Object(fields) = item else { panic!("output item") };
    let mut fields = fields.clone();
    fields.retain(|(key, _)| key != name);
    fields.push((name.into(), value));
    Json::Object(fields)
}

fn streamed_call(id: &str) -> Json {
    object(vec![
        ("type", text("custom_tool_call")),
        ("id", text(&format!("item-{id}"))),
        ("namespace", text("desen")),
        ("name", text("desen_authoring")),
        ("call_id", text(id)),
        ("input", text("{\"api\":1,\"method\":\"inspect\"}")),
    ])
}

fn custom_raw_call(id: &str, input: &str) -> Json {
    object(vec![
        ("type", text("custom_tool_call")),
        ("id", text(&format!("item-{id}"))),
        ("namespace", text("desen")),
        ("name", text("desen_authoring")),
        ("call_id", text(id)),
        ("input", text(input)),
    ])
}

#[test]
fn custom_raw_authoring_calls_apply_through_the_sdk_and_replay_exact_stateless_items() {
    let mut session = desen_core::authoring::Session::new();
    let opened = session.handle(&object(vec![
        ("api", number(1)),
        ("method", text("open")),
        (
            "files",
            object(vec![
                (
                    "package.dsn",
                    text("desen 1\n\npackage fixture/raw\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"),
                ),
                ("pages/work.dsn", text("page work\n\nthing card\n")),
            ]),
        ),
    ]));
    assert_eq!(opened.get("ok"), Some(&Json::Bool(true)));
    let request = object(vec![
        ("api", number(1)),
        ("id", number(9_007_199_254_740_991)),
        ("method", text("apply")),
        ("expected_revision", opened.get("revision").unwrap().clone()),
        (
            "commands",
            Json::Array(vec![object(vec![
                ("op", text("set")),
                ("target", text("pages/work.dsn#card@layout.flow")),
                ("value", object(vec![("$desen", text("vertical"))])),
            ])]),
        ),
    ]);
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let call = custom_raw_call("raw-call-😀", &request.to_text());
    let reasoning =
        object(vec![("type", text("reasoning")), ("encrypted_content", text("opaque-fixture-reasoning"))]);
    let items = vec![reasoning, call.clone()];
    fixture.script.streams.lock().unwrap().extend([terminal(items.clone()), terminal(Vec::new())]);
    let mut transport = begin_stream(&fixture, &connection);
    let Some(ProviderEvent::ToolCall { id, request: actual }) = transport.next().unwrap() else {
        panic!("a raw custom call must reach the existing SDK Session")
    };
    assert_eq!(id, "raw-call-😀");
    assert_eq!(actual, request);
    let reply = session.handle(&actual);
    assert_eq!(reply.get("ok"), Some(&Json::Bool(true)));
    let inspected = session.handle(&object(vec![("api", number(1)), ("method", text("inspect"))]));
    assert!(inspected.to_text().contains("layout.flow: vertical"));
    transport.tool_result(&id, &reply).unwrap();
    assert!(matches!(transport.next().unwrap(), Some(ProviderEvent::Completed)));
    let requests = fixture.script.calls.lock().unwrap();
    let inference = requests.iter().filter(|request| request.url == network::RESPONSES).collect::<Vec<_>>();
    assert_eq!(inference.len(), 2, "one initial request and one continuation, without retry");
    for (index, request) in inference.iter().enumerate() {
        let body = request.json.as_ref().unwrap();
        assert_eq!(body.get("tool_choice"), Some(&text(if index == 0 { "required" } else { "auto" })));
        let Json::Array(namespaces) = body.get("tools").unwrap() else { panic!("namespace") };
        let Json::Array(tools) = namespaces[0].get("tools").unwrap() else { panic!("tools") };
        assert_eq!(tools[0].get("type"), Some(&text("custom")));
        assert_eq!(tools[0].get("format"), Some(&object(vec![("type", text("text"))])));
        assert!(tools[0].get("parameters").is_none() && tools[0].get("strict").is_none());
    }
    let Json::Array(input) = inference[1].json.as_ref().unwrap().get("input").unwrap() else {
        panic!("stateless input")
    };
    assert_eq!(&input[1..3], items.as_slice());
    assert_eq!(
        input[3],
        object(vec![
            ("type", text("custom_tool_call_output")),
            ("call_id", text(&id)),
            ("output", text(&reply.to_text())),
        ])
    );
}

#[test]
fn output_accounting_is_invariant_under_nonempty_input_delta_partitions() {
    let files = object(vec![
        (
            "package.dsn",
            text("desen 1\n\npackage fixture/partitions\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"),
        ),
        ("pages/work.dsn", text("page work\n\nthing card\n")),
    ]);
    let mut accepted = None;
    for fragmented in [false, true] {
        let mut session = desen_core::authoring::Session::new();
        let opened = session.handle(&object(vec![
            ("api", number(1)),
            ("method", text("open")),
            ("files", files.clone()),
        ]));
        assert_eq!(opened.get("ok"), Some(&Json::Bool(true)));
        let request = object(vec![
            ("api", number(1)),
            ("id", number(9_007_199_254_740_991)),
            ("method", text("apply")),
            ("expected_revision", opened.get("revision").unwrap().clone()),
            (
                "commands",
                Json::Array(vec![object(vec![
                    ("op", text("set")),
                    ("target", text("pages/work.dsn#card@content.text.value")),
                    ("value", text(&format!("{}😀", "a".repeat(5000)))),
                ])]),
            ),
        ]);
        let raw = request.to_text();
        let call = custom_raw_call("partition-call", &raw);
        let mut wire =
            streamed_item("response.output_item.added", number(0), item_field(&call, "input", text("")));
        let parts = if fragmented {
            raw.chars().map(|character| character.to_string()).collect::<Vec<_>>()
        } else {
            vec![raw.clone()]
        };
        assert!(!fragmented || parts.len() > 4096);
        for part in parts {
            wire.push_str(&event_stream(object(vec![
                ("type", text("response.custom_tool_call_input.delta")),
                ("output_index", number(0)),
                ("delta", text(&part)),
            ])));
        }
        wire.push_str(&streamed_item("response.output_item.done", number(0), call.clone()));
        wire.push_str(&terminal(Vec::new()));
        let mut budget = limits();
        budget.output_items = 4096;
        let fixture = Fixture::with_limits(budget);
        let connection = fixture.connected();
        fixture.script.streams.lock().unwrap().extend([wire, terminal(Vec::new())]);
        let mut transport = begin_stream(&fixture, &connection);
        let Some(ProviderEvent::ToolCall { id, request: actual }) = transport.next().unwrap() else {
            panic!("partitioning one completed input must preserve its authoring call")
        };
        assert_eq!(actual, request);
        let reply = session.handle(&actual);
        assert_eq!(reply.get("ok"), Some(&Json::Bool(true)));
        let trace = session.take_applied_transaction().unwrap().to_json().unwrap();
        let inspected = session.handle(&object(vec![("api", number(1)), ("method", text("inspect"))]));
        let canonical = inspected.get("result").unwrap().get("files").unwrap().clone();
        let mut replay = desen_core::authoring::Session::new();
        let reopened = replay.handle(&object(vec![
            ("api", number(1)),
            ("method", text("open")),
            ("files", files.clone()),
        ]));
        let Json::Object(mut fields) = trace.clone() else { panic!("transaction") };
        fields.extend([
            ("api".into(), number(1)),
            ("method".into(), text("apply")),
            ("expected_revision".into(), reopened.get("revision").unwrap().clone()),
        ]);
        let replayed = replay.handle(&Json::Object(fields));
        assert_eq!(replayed.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(replayed.get("result").unwrap().get("files"), Some(&canonical));
        if let Some((expected_files, expected_trace)) = &accepted {
            assert_eq!(&canonical, expected_files);
            assert_eq!(&trace, expected_trace);
        } else {
            accepted = Some((canonical, trace));
        }
        transport.tool_result(&id, &reply).unwrap();
        assert!(matches!(transport.next().unwrap(), Some(ProviderEvent::Completed)));
        let requests = fixture.script.calls.lock().unwrap();
        let inference =
            requests.iter().filter(|request| request.url == network::RESPONSES).collect::<Vec<_>>();
        assert_eq!(inference.len(), 2);
        let Json::Array(input) = inference[1].json.as_ref().unwrap().get("input").unwrap() else {
            panic!("history")
        };
        assert_eq!(input[1], call);
        assert_eq!(input[2].get("output"), Some(&text(&reply.to_text())));
    }
}

#[test]
fn output_accounting_counts_all_items_once_and_across_http_rounds() {
    for framing in ["terminal", "done", "added-done"] {
        for excess in [false, true] {
            let mut budget = limits();
            budget.output_items = 4;
            let fixture = Fixture::with_limits(budget);
            let connection = fixture.connected();
            let first = vec![
                object(vec![("type", text("reasoning")), ("id", text("reason"))]),
                object(vec![("type", text("future-item-type")), ("id", text("unknown"))]),
                streamed_call("first-call"),
            ];
            let mut second = vec![streamed_call("second-call")];
            if excess {
                second.push(object(vec![("type", text("message")), ("content", Json::Array(Vec::new()))]));
            }
            let frame = |items: &[Json]| {
                let mut wire = String::new();
                if framing != "terminal" {
                    for (index, item) in items.iter().enumerate() {
                        if framing == "added-done" {
                            wire.push_str(&streamed_item(
                                "response.output_item.added",
                                number(index as u64),
                                item.clone(),
                            ));
                        }
                        wire.push_str(&streamed_item(
                            "response.output_item.done",
                            number(index as u64),
                            item.clone(),
                        ));
                    }
                }
                wire.push_str(&terminal(if framing == "done" { Vec::new() } else { items.to_vec() }));
                wire
            };
            fixture.script.streams.lock().unwrap().extend([
                frame(&first),
                frame(&second),
                terminal(Vec::new()),
            ]);
            let mut transport = begin_stream(&fixture, &connection);
            let Some(ProviderEvent::ToolCall { id, .. }) = transport.next().unwrap() else {
                panic!("first tool")
            };
            transport.tool_result(&id, &object(vec![("ok", Json::Bool(true))])).unwrap();
            if excess {
                assert_eq!(
                    transport.next().unwrap_err().kind,
                    FailureKind::ResourceLimit,
                    "{framing}: the fifth item must not yield any tool"
                );
            } else {
                let Some(ProviderEvent::ToolCall { id, .. }) = transport.next().unwrap() else {
                    panic!("fourth item")
                };
                transport.tool_result(&id, &object(vec![("ok", Json::Bool(true))])).unwrap();
                assert!(
                    matches!(transport.next().unwrap(), Some(ProviderEvent::Completed)),
                    "{framing}: added/done/terminal must share one reservation"
                );
            }
        }
    }
    let mut budget = limits();
    budget.output_items = 4;
    let fixture = Fixture::with_limits(budget);
    let connection = fixture.connected();
    fixture.script.streams.lock().unwrap().extend([
        terminal(vec![
            object(vec![("type", text("reasoning"))]),
            object(vec![("type", text("message"))]),
            streamed_call("first-call"),
        ]),
        format!(
            "{}{}",
            streamed_item("response.output_item.added", number(0), streamed_call("pending-fourth")),
            streamed_item("response.output_item.added", number(1), streamed_call("pending-fifth"))
        ),
    ]);
    let mut transport = begin_stream(&fixture, &connection);
    let Some(ProviderEvent::ToolCall { id, .. }) = transport.next().unwrap() else { panic!("first tool") };
    transport.tool_result(&id, &object(vec![("ok", Json::Bool(true))])).unwrap();
    assert_eq!(
        transport.next().unwrap_err().kind,
        FailureKind::ResourceLimit,
        "unfinished items must reserve capacity without a done or terminal event"
    );
}

#[test]
fn custom_raw_authoring_input_rejects_lossy_ids_and_non_request_text_before_execution() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let mut invalid = ["1.0000000000000001", "1e0", "-0", "9007199254740992"]
        .map(|id| format!("{{\"api\":1,\"id\":{id},\"method\":\"inspect\"}}"))
        .to_vec();
    invalid.extend([
        "```json\n{\"api\":1,\"method\":\"inspect\"}\n```".into(),
        "{\"api\":1,\"method\":\"inspect\"} trailing".into(),
        "[]".into(),
        "null".into(),
    ]);
    for input in invalid {
        fixture.script.streams.lock().unwrap().push_back(terminal(vec![custom_raw_call("invalid", &input)]));
        let mut transport = begin_stream(&fixture, &connection);
        assert_eq!(transport.next().unwrap_err().kind, FailureKind::InvalidProposal);
    }
}

#[test]
fn custom_raw_authoring_stream_waits_for_completed_and_rejects_conflicting_frames() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let call = custom_raw_call("raw-stream", "{\"api\":1,\"method\":\"inspect\"}");
    let done = streamed_item("response.output_item.done", number(0), call.clone());
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *fixture.script.stream_body.lock().unwrap() = Some(Box::new(CompletionGate {
        prefix: Cursor::new(done.clone().into_bytes()),
        terminal: Cursor::new(terminal(Vec::new()).into_bytes()),
        entered: Some(entered_tx),
        release: release_rx,
    }));
    fixture.script.streams.lock().unwrap().push_back(String::new());
    let mut transport = begin_stream(&fixture, &connection);
    let (event_tx, event_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let event = transport.next();
        event_tx.send(()).unwrap();
        event
    });
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(event_rx.recv_timeout(Duration::from_millis(30)).is_err());
    release_tx.send(()).unwrap();
    assert!(matches!(worker.join().unwrap().unwrap(), Some(ProviderEvent::ToolCall { .. })));
    for (wire, expected) in [
        (done.clone(), FailureKind::InterruptedStream),
        (format!("{done}{done}{}", terminal(Vec::new())), FailureKind::InvalidProposal),
        (
            format!("{done}{}", terminal(vec![item_field(&call, "input", text("{}"))])),
            FailureKind::InvalidProposal,
        ),
        (terminal(vec![item_field(&call, "namespace", text("foreign"))]), FailureKind::InvalidProposal),
    ] {
        fixture.script.streams.lock().unwrap().push_back(wire);
        let mut transport = begin_stream(&fixture, &connection);
        assert_eq!(transport.next().unwrap_err().kind, expected);
    }
}

struct CompletionGate {
    prefix: Cursor<Vec<u8>>,
    terminal: Cursor<Vec<u8>>,
    entered: Option<mpsc::Sender<()>>,
    release: mpsc::Receiver<()>,
}
impl Read for CompletionGate {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.prefix.read(buffer)?;
        if count != 0 {
            return Ok(count);
        }
        if let Some(entered) = self.entered.take() {
            entered.send(()).unwrap();
            self.release.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        self.terminal.read(buffer)
    }
}

#[test]
fn streamed_output_items_wait_for_completion_and_replay_full_items_in_index_order() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let call = streamed_call("stream-call-😀");
    let reasoning = object(vec![
        ("type", text("reasoning")),
        ("id", text("reasoning-item")),
        ("summary", Json::Array(Vec::new())),
        ("encrypted_content", text("final-encrypted-reasoning")),
    ]);
    let message = object(vec![
        ("type", text("message")),
        ("id", text("message-item")),
        ("role", text("assistant")),
        ("phase", text("commentary")),
        (
            "content",
            Json::Array(vec![object(vec![("type", text("output_text")), ("text", text("Inspecting."))])]),
        ),
    ]);
    let items = [reasoning, message, call];
    let mut prefix = String::new();
    for (index, item) in items.iter().enumerate() {
        let added = match index {
            0 => item_field(item, "encrypted_content", text("unfinished-encrypted-reasoning")),
            2 => item_field(item, "input", text("")),
            _ => item.clone(),
        };
        prefix.push_str(&streamed_item("response.output_item.added", number(index as u64), added));
    }
    // Parallel outputs may finish in a different order; output_index defines replay order.
    for index in [2, 0, 1] {
        prefix.push_str(&streamed_item(
            "response.output_item.done",
            number(index as u64),
            items[index].clone(),
        ));
    }
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *fixture.script.stream_body.lock().unwrap() = Some(Box::new(CompletionGate {
        prefix: Cursor::new(prefix.into_bytes()),
        terminal: Cursor::new(terminal(Vec::new()).into_bytes()),
        entered: Some(entered_tx),
        release: release_rx,
    }));
    let second = streamed_call("second-call");
    fixture.script.streams.lock().unwrap().extend([
        String::new(),
        format!(
            "{}{}",
            streamed_item("response.output_item.done", number(0), second.clone()),
            terminal(vec![second.clone()])
        ),
        terminal(Vec::new()),
    ]);
    let mut transport = begin_stream(&fixture, &connection);
    let (event_tx, event_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let event = transport.next();
        event_tx.send(()).unwrap();
        (transport, event)
    });
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(
        event_rx.recv_timeout(Duration::from_millis(30)).is_err(),
        "no tool may execute before response.completed"
    );
    release_tx.send(()).unwrap();
    let (mut transport, event) = worker.join().unwrap();
    assert!(matches!(event.unwrap(), Some(ProviderEvent::Progress(value)) if value == "Inspecting."));
    let Some(ProviderEvent::ToolCall { id, request }) = transport.next().unwrap() else {
        panic!("a genuine completed stream must retain its finalized authoring call")
    };
    assert_eq!(id, "stream-call-😀");
    assert_eq!(request, parse(b"{\"api\":1,\"method\":\"inspect\"}").unwrap());
    let reply = object(vec![("ok", Json::Bool(true))]);
    transport.tool_result(&id, &reply).unwrap();
    let Some(ProviderEvent::ToolCall { id, .. }) = transport.next().unwrap() else { panic!("second tool") };
    assert_eq!(id, "second-call");
    transport.tool_result(&id, &reply).unwrap();
    assert!(matches!(transport.next().unwrap(), Some(ProviderEvent::Completed)));
    let requests = fixture.script.calls.lock().unwrap();
    let inference = requests.iter().filter(|request| request.url == network::RESPONSES).collect::<Vec<_>>();
    assert_eq!(inference.len(), 3, "no retry");
    let Some(Json::Array(input)) = inference[2].json.as_ref().unwrap().get("input") else { panic!("input") };
    assert_eq!(&input[1..4], &items);
    assert_eq!(input[4].get("call_id"), items[2].get("call_id"));
    assert_eq!(input[5], second);
    assert_eq!(input[6].get("call_id"), second.get("call_id"));
}

#[test]
fn streamed_output_items_reject_conflicts_incomplete_items_and_invalid_authoring_before_execution() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let call = streamed_call("guard-call");
    let done = streamed_item("response.output_item.done", number(0), call.clone());
    let added = streamed_item("response.output_item.added", number(0), item_field(&call, "input", text("")));
    let empty = terminal(Vec::new());
    let mut cases = vec![
        (format!("{done}{done}{empty}"), FailureKind::InvalidProposal),
        (
            format!("{}{empty}", streamed_item("response.output_item.done", number(1), call.clone())),
            FailureKind::InvalidProposal,
        ),
        (format!("{added}{empty}"), FailureKind::InvalidProposal),
        (format!("{done}{added}{empty}"), FailureKind::InvalidProposal),
        (format!("{added}{added}{done}{empty}"), FailureKind::InvalidProposal),
        (
            format!(
                "{added}{}{empty}",
                streamed_item(
                    "response.output_item.done",
                    number(0),
                    item_field(&call, "id", text("different-item"))
                )
            ),
            FailureKind::InvalidProposal,
        ),
        (
            format!("{done}{}", terminal(vec![item_field(&call, "input", text("{}"))])),
            FailureKind::InvalidProposal,
        ),
        (
            format!("{done}{}", terminal(vec![call.clone(), streamed_call("unexpected-extra")])),
            FailureKind::InvalidProposal,
        ),
        (
            format!(
                "{done}{}{empty}",
                streamed_item(
                    "response.output_item.done",
                    number(1),
                    item_field(&call, "id", text("another-item"))
                )
            ),
            FailureKind::InvalidProposal,
        ),
        (
            format!("{done}{}", event_stream(object(vec![("type", text("response.incomplete"))]))),
            FailureKind::IncompleteResponse,
        ),
        (done.clone(), FailureKind::InterruptedStream),
    ];
    for index in [Json::Number(-1.), Json::Number(0.5), text("0"), number(9_007_199_254_740_992)] {
        cases.push((
            format!("{}{empty}", streamed_item("response.output_item.done", index, call.clone())),
            FailureKind::InvalidProposal,
        ));
    }
    for item in [
        item_field(&call, "namespace", text("foreign")),
        item_field(&call, "input", text("[]")),
        item_field(&call, "input", text("{\"api\":1,\"id\":1.0000000000000001,\"method\":\"inspect\"}")),
    ] {
        cases.push((
            format!("{}{empty}", streamed_item("response.output_item.done", number(0), item)),
            FailureKind::InvalidProposal,
        ));
    }
    let legacy = object(vec![
        ("type", text("function_call")),
        ("namespace", text("desen")),
        ("name", text("desen_authoring")),
        ("call_id", text("legacy-call")),
        ("arguments", text(&object(vec![("request", text("{\"api\":1,\"method\":\"inspect\"}"))]).to_text())),
    ]);
    cases.push((terminal(vec![legacy]), FailureKind::InvalidProposal));
    for (wire, expected) in cases {
        fixture.script.streams.lock().unwrap().push_back(wire);
        let mut transport = begin_stream(&fixture, &connection);
        assert_eq!(
            transport.next().unwrap_err().kind,
            expected,
            "invalid streamed output must not yield a ToolCall or Completed"
        );
    }
}

fn shape_child(test: &str, case: &str) -> String {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("DESEN_TEST_RESPONSE_SHAPE", case)
        .output()
        .unwrap();
    assert!(output.status.success(), "child failed: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stderr).unwrap()
}

fn shape_summary(stderr: &str) -> Json {
    let mut lines = stderr.lines().filter_map(|line| line.strip_prefix("chatgpt-inference shape="));
    let line = lines.next().expect("Responses inference must report bounded shape diagnostics");
    assert!(lines.next().is_none(), "one diagnostic line per terminal no-tool or failed inference");
    assert!(!stderr.contains("private-"), "raw provider fields must not be logged");
    parse(line.as_bytes()).unwrap()
}

fn resource_limit_scenario(case: &str) {
    let mut limits = limits();
    let created =
        event_stream(object(vec![("type", text("response.created")), ("id", text("private-response-id"))]));
    let wire = match case {
        "wire" => {
            limits.stream_bytes = created.len() + 7;
            format!("{created}{}", event_stream(object(vec![("type", text("private-event-type"))])))
        }
        "event" => format!(
            "{created}{}",
            event_stream(object(vec![
                ("type", text("response.custom_tool_call_input.done")),
                ("input", text(&format!("private-{}", "x".repeat(limits.body_bytes)))),
            ]))
        ),
        "items" => {
            limits.output_items = 4;
            format!(
                "{created}{}",
                terminal(vec![
                    object(vec![("type", text("reasoning"))]),
                    object(vec![("type", text("message"))]),
                    object(vec![("type", text("private-future-item"))]),
                    streamed_call("private-second-call"),
                ])
            )
        }
        "retained" => terminal(vec![object(vec![
            ("type", text("reasoning")),
            ("encrypted_content", text(&format!("private-{}", "x".repeat(limits.body_bytes / 2)))),
        ])]),
        "unknown" | "empty-delta" | "comments" => {
            let unit = match case {
                "unknown" => event_stream(object(vec![("type", text("private-event-type"))])),
                "empty-delta" => event_stream(object(vec![
                    ("type", text("response.custom_tool_call_input.delta")),
                    ("delta", text("")),
                ])),
                _ => ": private-comment\n\n".into(),
            };
            limits.stream_bytes = created.len() + unit.len() * 5000 + 7;
            format!("{created}{}", unit.repeat(5001))
        }
        _ => panic!("known resource limit case"),
    };
    let fixture = Fixture::with_limits(limits);
    let connection = fixture.connected();
    if case == "items" {
        fixture
            .script
            .streams
            .lock()
            .unwrap()
            .push_back(format!("{created}{}", terminal(vec![streamed_call("private-first-call")])));
    }
    if case == "retained" {
        fixture.script.streams.lock().unwrap().push_back(terminal(vec![
            object(vec![
                ("type", text("reasoning")),
                ("encrypted_content", text(&format!("private-{}", "x".repeat(limits.body_bytes / 2)))),
            ]),
            streamed_call("private-first-call"),
        ]));
    }
    fixture.script.streams.lock().unwrap().push_back(wire);
    let mut transport = begin_stream(&fixture, &connection);
    if matches!(case, "items" | "retained") {
        let Some(ProviderEvent::ToolCall { id, .. }) = transport.next().unwrap() else {
            panic!("first inference must yield its genuine tool")
        };
        transport.tool_result(&id, &object(vec![("text", text("private-tool-result"))])).unwrap();
    }
    let failure = transport.next().unwrap_err();
    assert_eq!(failure.kind, FailureKind::ResourceLimit);
    assert_eq!(failure.http_status, Some(200));
}

#[test]
fn resource_limit_diagnostics_separate_wire_frame_and_global_items_without_private_values() {
    const NAME: &str = "ai::openai::tests::resource_limit_diagnostics_separate_wire_frame_and_global_items_without_private_values";
    if let Ok(case) = std::env::var("DESEN_TEST_RESPONSE_SHAPE") {
        resource_limit_scenario(&case);
        return;
    }
    for (case, stage) in [
        ("wire", "stream-bytes"),
        ("event", "sse-event-bytes"),
        ("items", "output-items"),
        ("retained", "other"),
        ("unknown", "stream-bytes"),
        ("empty-delta", "stream-bytes"),
        ("comments", "stream-bytes"),
    ] {
        let summary = shape_summary(&shape_child(NAME, case));
        assert_eq!(summary.get("reason"), Some(&text("failure")));
        let diagnostic =
            summary.get("resource_limit").expect("the exact local ResourceLimit guard must be measured");
        assert_eq!(diagnostic.get("stage"), Some(&text(stage)));
        let measured = |key| match diagnostic.get(key) {
            Some(Json::Number(value)) => *value,
            _ => panic!("numeric limit diagnostic"),
        };
        match case {
            "wire" => {
                assert_eq!(measured("wire_bytes"), measured("wire_limit") + 1.);
                assert_eq!(measured("total_events"), 1.);
                assert_eq!(diagnostic.get("event_data_budget_bytes"), Some(&Json::Null));
            }
            "event" => {
                assert!(measured("event_data_budget_bytes") > measured("event_limit"));
                assert!(measured("wire_bytes") > measured("event_limit"));
                assert!(measured("wire_bytes") <= measured("wire_limit"));
                assert_eq!(measured("total_events"), 1.);
            }
            "items" => {
                assert_eq!(measured("total_events"), 4.);
                assert_eq!(measured("output_items"), 5.);
                assert_eq!(measured("output_items_limit"), 4.);
                assert_eq!(
                    summary.get("events").unwrap(),
                    &object(vec![("response.created", number(1)), ("response.completed", number(1)),])
                );
                assert_eq!(diagnostic.get("event_data_budget_bytes"), Some(&Json::Null));
            }
            "retained" => {
                assert_eq!(measured("output_items"), 3.);
                assert!(measured("wire_bytes") > measured("event_limit"));
                assert!(measured("wire_bytes") < measured("wire_limit"));
                assert_eq!(diagnostic.get("event_data_budget_bytes"), Some(&Json::Null));
            }
            "unknown" | "empty-delta" | "comments" => {
                assert_eq!(measured("wire_bytes"), measured("wire_limit") + 1.);
                assert_eq!(measured("output_items"), 0.);
                assert_eq!(measured("total_events"), if case == "comments" { 1. } else { 5001. });
                assert_eq!(diagnostic.get("event_data_budget_bytes"), Some(&Json::Null));
            }
            _ => unreachable!(),
        }
    }
}

fn shape_scenario(case: &str) {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let request = object(vec![("api", number(1)), ("method", text("inspect"))]);
    let call = object(vec![
        ("type", text("custom_tool_call")),
        ("namespace", text("desen")),
        ("name", text("desen_authoring")),
        ("call_id", text("private-call-id")),
        ("input", text(&request.to_text())),
    ]);
    let mut content = vec![
        object(vec![("type", text("output_text")), ("text", text("private-model-text"))]),
        object(vec![("type", text("private-content-type")), ("value", text("private-content"))]),
    ];
    if case == "refusal" {
        content.push(object(vec![("type", text("refusal")), ("refusal", text("private-refusal"))]));
    }
    let message = object(vec![
        ("type", text("message")),
        ("id", text("private-message-id")),
        ("content", Json::Array(content)),
    ]);
    let mut items = vec![
        call.clone(),
        message.clone(),
        object(vec![("type", text("reasoning")), ("encrypted_content", text("private-encrypted"))]),
        object(vec![("type", text("private-item-type")), ("value", text("private-item"))]),
    ];
    if case == "legacy" {
        items.push(object(vec![
            ("type", text("function_call")),
            ("namespace", text("desen")),
            ("name", text("desen_authoring")),
            ("call_id", text("private-legacy-call")),
            ("arguments", text(&object(vec![("request", text(&request.to_text()))]).to_text())),
        ]));
    }
    match case {
        "prose" | "refusal" => items = vec![message.clone()],
        "thin" | "choice-function" => {
            items.remove(0);
        }
        _ => {}
    }
    let mut wire = event_stream(object(vec![("type", text("response.created"))]));
    if !matches!(case, "thin" | "prose" | "refusal" | "choice-function") {
        wire.push_str(&streamed_item("response.output_item.added", number(0), call.clone()));
    }
    for kind in ["response.custom_tool_call_input.delta", "response.custom_tool_call_input.done"] {
        let field = if kind.ends_with(".delta") { "delta" } else { "input" };
        wire.push_str(&event_stream(object(vec![("type", text(kind)), (field, text("private-input"))])));
    }
    for (index, item) in items.iter().enumerate() {
        wire.push_str(&streamed_item("response.output_item.done", number(index as u64), item.clone()));
    }
    wire.push_str(&event_stream(object(vec![
        ("type", text("private-event-type")),
        ("id", text("private-event-id")),
    ])));
    if case == "refusal" {
        for kind in ["response.refusal.delta", "response.refusal.done"] {
            wire.push_str(&event_stream(object(vec![
                ("type", text(kind)),
                ("refusal", text("private-refusal")),
            ])));
        }
    }
    if case != "eof" {
        let choice = match case {
            "prose" | "reset" => text("auto"),
            "refusal" => text("none"),
            "choice-function" => object(vec![("type", text("function")), ("name", text("private-selector"))]),
            "null" | "other" => text("private-choice"),
            _ => text("required"),
        };
        let mut response = vec![("status", text("completed")), ("tool_choice", choice)];
        let output = match case {
            "prose" | "refusal" => Json::Array(vec![message]),
            "null" => Json::Null,
            "other" => object(vec![("private-field", text("private-value"))]),
            "foreign" => {
                let mut foreign = call.clone();
                let Json::Object(fields) = &mut foreign else { panic!("call object") };
                fields.retain(|(key, _)| key != "namespace");
                fields.push(("namespace".into(), text("private-foreign-namespace")));
                Json::Array(vec![foreign])
            }
            "reset" => Json::Array(items),
            _ => Json::Array(Vec::new()),
        };
        if case != "missing" {
            response.push(("output", output));
        }
        wire.push_str(&event_stream(object(vec![
            ("type", text("response.completed")),
            ("response", object(response)),
        ])));
    }
    fixture.script.streams.lock().unwrap().push_back(wire);
    if case == "reset" {
        fixture.script.streams.lock().unwrap().push_back(event_stream(object(vec![
            ("type", text("response.completed")),
            ("response", object(vec![("status", text("completed")), ("output", Json::Array(Vec::new()))])),
        ])));
    }
    let mut transport = begin_stream(&fixture, &connection);
    match case {
        "eof" | "null" | "other" | "missing" | "foreign" | "legacy" => {
            let failure = transport.next().unwrap_err();
            let expected = match case {
                "eof" => FailureKind::InterruptedStream,
                "foreign" | "legacy" => FailureKind::InvalidProposal,
                _ => FailureKind::MalformedResponse,
            };
            assert_eq!(failure.kind, expected);
            assert_eq!(failure.http_status, Some(200));
        }
        "reset" => {
            let Some(ProviderEvent::ToolCall { id, request: actual }) = transport.next().unwrap() else {
                panic!("a genuine terminal tool call is still executed")
            };
            assert_eq!(actual, request);
            transport.tool_result(&id, &object(vec![("ok", Json::Bool(true))])).unwrap();
            assert!(matches!(transport.next().unwrap(), Some(ProviderEvent::Completed)));
        }
        _ => assert!(matches!(transport.next().unwrap(), Some(ProviderEvent::Completed))),
    }
    let requests = fixture.script.calls.lock().unwrap();
    assert_eq!(
        requests.iter().filter(|request| request.url == network::RESPONSES).count(),
        if case == "reset" { 2 } else { 1 }
    );
}

#[test]
fn response_shape_diagnostics_distinguish_streamed_items_from_thin_text_and_refusal_terminals() {
    const NAME: &str = "ai::openai::tests::response_shape_diagnostics_distinguish_streamed_items_from_thin_text_and_refusal_terminals";
    if let Ok(case) = std::env::var("DESEN_TEST_RESPONSE_SHAPE") {
        shape_scenario(&case);
        return;
    }
    for (case, choice) in
        [("thin", "required"), ("prose", "auto"), ("refusal", "none"), ("choice-function", "function")]
    {
        let summary = shape_summary(&shape_child(NAME, case));
        assert_eq!(summary.get("reason"), Some(&text("completed-no-tool")));
        assert_eq!(summary.get("output_shape"), Some(&text("array")));
        assert_eq!(summary.get("terminal_choice"), Some(&text(choice)));
        assert_eq!(summary.get("done_refusal"), Some(&Json::Bool(case == "refusal")));
        assert_eq!(summary.get("terminal_refusal"), Some(&Json::Bool(case == "refusal")));
        let events = summary.get("events").unwrap();
        assert_eq!(
            events.get("response.output_item.done"),
            Some(&number(if matches!(case, "prose" | "refusal") { 1 } else { 3 }))
        );
        assert_eq!(events.get("response.custom_tool_call_input.done"), Some(&number(1)));
        assert_eq!(events.get("response.completed"), Some(&number(1)));
        assert_eq!(events.get("other"), Some(&number(1)));
        let done = summary.get("done_items").unwrap();
        assert_eq!(done.get("custom_tool_call"), None);
        assert_eq!(done.get("message"), Some(&number(1)));
        assert_eq!(done.get("function_call"), None);
        for kind in ["reasoning", "other"] {
            assert_eq!(done.get(kind), (!matches!(case, "prose" | "refusal")).then(|| number(1)).as_ref());
        }
        if matches!(case, "prose" | "refusal") {
            assert_eq!(summary.get("terminal_items").unwrap().get("message"), Some(&number(1)));
            let content = summary.get("terminal_content").unwrap();
            assert_eq!(content.get("output_text"), Some(&number(1)));
            assert_eq!(content.get("other"), Some(&number(1)));
            assert_eq!(content.get("refusal"), (case == "refusal").then(|| number(1)).as_ref());
        } else {
            assert_eq!(summary.get("terminal_items"), Some(&object(Vec::new())));
            assert_eq!(summary.get("terminal_content"), Some(&object(Vec::new())));
        }
    }
}

#[test]
fn response_shape_diagnostics_preserve_failures_privacy_and_reset_after_real_tool_results() {
    const NAME: &str = "ai::openai::tests::response_shape_diagnostics_preserve_failures_privacy_and_reset_after_real_tool_results";
    if let Ok(case) = std::env::var("DESEN_TEST_RESPONSE_SHAPE") {
        shape_scenario(&case);
        return;
    }
    for (case, shape) in [
        ("eof", "unseen"),
        ("null", "null"),
        ("other", "other"),
        ("missing", "missing"),
        ("foreign", "array"),
        ("legacy", "array"),
        ("reset", "array"),
    ] {
        let summary = shape_summary(&shape_child(NAME, case));
        assert_eq!(
            summary.get("reason"),
            Some(&text(if case == "reset" { "completed-no-tool" } else { "failure" }))
        );
        assert_eq!(summary.get("output_shape"), Some(&text(shape)));
        assert_eq!(summary.get("terminal_refusal"), Some(&Json::Bool(false)));
        if case == "reset" {
            assert_eq!(summary.get("events"), Some(&object(vec![("response.completed", number(1))])));
            assert_eq!(summary.get("done_items"), Some(&object(Vec::new())));
            assert_eq!(summary.get("terminal_items"), Some(&object(Vec::new())));
            assert_eq!(summary.get("terminal_choice"), Some(&text("missing")));
        } else {
            assert_eq!(summary.get("done_items").unwrap().get("custom_tool_call"), Some(&number(1)));
            if case == "legacy" {
                assert_eq!(summary.get("done_items").unwrap().get("function_call"), Some(&number(1)));
            }
        }
    }
}

#[test]
fn subscription_tools_use_an_exact_namespace_pair_and_preserve_every_stateless_output() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let request = object(vec![("api", number(1)), ("method", text("inspect"))]);
    let input = request.to_text();
    let call_id = "call-opaque-😀";
    let reasoning = object(vec![
        ("type", text("reasoning")),
        ("id", text("rs_fixture")),
        ("summary", Json::Array(Vec::new())),
        ("encrypted_content", text("opaque-fixture-reasoning")),
    ]);
    let assistant = object(vec![
        ("type", text("message")),
        ("id", text("msg_fixture")),
        ("role", text("assistant")),
        ("phase", text("commentary")),
        (
            "content",
            Json::Array(vec![object(vec![
                ("type", text("output_text")),
                ("text", text("Inspecting the document.")),
            ])]),
        ),
    ]);
    let call = object(vec![
        ("type", text("custom_tool_call")),
        ("namespace", text("desen")),
        ("name", text("desen_authoring")),
        ("call_id", text(call_id)),
        ("input", text(&input)),
    ]);
    let outputs = vec![reasoning, assistant, call];
    fixture.script.streams.lock().unwrap().extend([terminal(outputs.clone()), terminal(Vec::new())]);
    let mut transport = begin_stream(&fixture, &connection);
    assert!(
        matches!(transport.next().unwrap(), Some(ProviderEvent::Progress(value)) if value == "Inspecting the document.")
    );
    let ProviderEvent::ToolCall { id, request: actual } = transport.next().unwrap().unwrap() else {
        panic!("namespaced authoring call")
    };
    assert_eq!(id, call_id);
    assert_eq!(actual, request);
    let result = object(vec![("ok", Json::Bool(true))]);
    transport.tool_result(&id, &result).unwrap();
    assert!(matches!(transport.next().unwrap(), Some(ProviderEvent::Completed)));
    let requests = fixture.script.calls.lock().unwrap();
    let inference = requests.iter().filter(|request| request.url == network::RESPONSES).collect::<Vec<_>>();
    assert_eq!(inference.len(), 2);
    for request in &inference {
        let body = request.json.as_ref().unwrap();
        let Some(Json::Array(tools)) = body.get("tools") else { panic!("tool namespace") };
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].get("type"), Some(&text("namespace")));
        assert_eq!(tools[0].get("name"), Some(&text("desen")));
        let Some(Json::Array(functions)) = tools[0].get("tools") else { panic!("namespaced functions") };
        assert_eq!(functions.len(), 1);
        assert_eq!(functions[0].get("type"), Some(&text("custom")));
        assert_eq!(functions[0].get("name"), Some(&text("desen_authoring")));
        assert_eq!(functions[0].get("format"), Some(&object(vec![("type", text("text"))])));
        assert!(functions[0].get("strict").is_none() && functions[0].get("parameters").is_none());
        assert_eq!(body.get("store"), Some(&Json::Bool(false)));
        assert_eq!(body.get("stream"), Some(&Json::Bool(true)));
    }
    let Some(Json::Array(input)) = inference[1].json.as_ref().unwrap().get("input") else {
        panic!("stateless replay")
    };
    assert_eq!(&input[1..4], outputs.as_slice());
    let output = input.last().unwrap();
    assert_eq!(output.get("type"), Some(&text("custom_tool_call_output")));
    assert_eq!(output.get("name"), None);
    assert_eq!(output.get("namespace"), None);
    assert_eq!(output.get("call_id"), Some(&text(call_id)));
    assert_eq!(output.get("output"), Some(&text(&result.to_text())));
}

#[test]
fn subscription_tool_calls_reject_foreign_missing_and_concatenated_namespaces() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    for (namespace, name) in [
        (Some("other"), "desen_authoring"),
        (None, "desen_authoring"),
        (Some("desen"), "other"),
        (None, "desen.desen_authoring"),
    ] {
        let input = "{\"api\":1,\"method\":\"inspect\"}".to_string();
        let mut call = vec![
            ("type", text("custom_tool_call")),
            ("name", text(name)),
            ("call_id", text("call-namespace")),
            ("input", text(&input)),
        ];
        if let Some(namespace) = namespace {
            call.push(("namespace", text(namespace)));
        }
        fixture.script.streams.lock().unwrap().push_back(terminal(vec![object(call)]));
        let mut transport = begin_stream(&fixture, &connection);
        assert_eq!(transport.next().unwrap_err().kind, FailureKind::InvalidProposal, "{namespace:?}:{name}");
    }
}

#[test]
fn explicit_subscription_failures_preserve_safe_codes_and_the_actual_stream_head() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    *fixture.script.stream_request_id.lock().unwrap() = Some("req_fixture_stream".into());
    for (code, kind) in [
        ("subscription_sharing_usage_limit_exceeded", "Quota"),
        ("subscription_sharing_usage_unavailable", "Unavailable"),
        ("subscription_sharing_user_unavailable", "Unavailable"),
        ("subscription_sharing_user_not_eligible", "Permission"),
        ("subscription_sharing_route_not_supported", "Permission"),
        ("chatpass_v2_scope_not_authorized", "Permission"),
        ("chatpass_v2_invalid_authorization_context", "Permission"),
        ("subscription_sharing_unsupported_capability", "InvalidRequest"),
        ("subscription_sharing_invalid_user", "Reauthentication"),
    ] {
        fixture.script.streams.lock().unwrap().push_back(event_stream(object(vec![
            ("type", text("response.failed")),
            (
                "response",
                object(vec![
                    ("status", text("failed")),
                    (
                        "error",
                        object(vec![("code", text(code)), ("message", text("private-fixture-detail"))]),
                    ),
                ]),
            ),
        ])));
        let mut transport = begin_stream(&fixture, &connection);
        let failure = transport.next().unwrap_err();
        assert_eq!(format!("{:?}", failure.kind), kind, "{code}");
        assert_eq!(failure.provider_code.as_deref(), Some(code));
        assert_eq!(failure.http_status, Some(200), "preserve HTTP head, not a code-derived status");
        assert_eq!(failure.request_id.as_deref(), Some("req_fixture_stream"));
        assert!(!format!("{failure:?}").contains("private-fixture-detail"));
    }
    let requests = fixture.script.calls.lock().unwrap();
    assert_eq!(requests.iter().filter(|request| request.url == network::RESPONSES).count(), 9);
    assert!(fixture.adapter.0.store.registration().unwrap().unwrap().tokens.is_some());
}

#[test]
fn a_successful_http_head_with_non_stream_content_is_an_unexpected_content_type() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    *fixture.script.stream_request_id.lock().unwrap() = Some("req_fixture_content_type".into());
    for content_type in ["application/json", "text/html", ""] {
        *fixture.script.stream_content_type.lock().unwrap() = Some(content_type.into());
        fixture
            .script
            .streams
            .lock()
            .unwrap()
            .push_back("{\"message\":\"private-unexpected-content\"}".into());
        let failure = match try_begin_stream(&fixture, &connection) {
            Ok(_) => panic!("a non-stream body must not begin a generation"),
            Err(failure) => failure,
        };
        assert_eq!(format!("{:?}", failure.kind), "UnexpectedContentType", "{content_type}");
        assert_eq!(failure.http_status, Some(200));
        assert_eq!(failure.request_id.as_deref(), Some("req_fixture_content_type"));
        assert_eq!(failure.provider_code, None, "local protocol classification is not a provider code");
        assert!(!format!("{failure:?}").contains("private-unexpected-content"));
    }
    for (content_type, state) in [
        ("application/json", network::ContentTypeState::Present),
        ("text/plain", network::ContentTypeState::Present),
        ("", network::ContentTypeState::Empty),
        ("", network::ContentTypeState::InvalidText),
    ] {
        *fixture.script.stream_content_type.lock().unwrap() = Some(content_type.into());
        fixture.script.streams.lock().unwrap().push_back(terminal(Vec::new()));
        // An explicit wrong/empty/invalid header cannot be overridden by SSE bytes.
        *fixture.script.stream_content_type_state.lock().unwrap() = Some(state);
        let failure = match try_begin_stream(&fixture, &connection) {
            Ok(_) => panic!("an explicit non-SSE header must be rejected"),
            Err(failure) => failure,
        };
        assert_eq!(failure.kind, FailureKind::UnexpectedContentType);
        assert_eq!(failure.http_status, Some(200));
        assert_eq!(failure.request_id.as_deref(), Some("req_fixture_content_type"));
    }
}

#[test]
fn unexpected_content_retains_only_known_codes_without_private_response_details() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    *fixture.script.stream_request_id.lock().unwrap() = Some("req_fixture_unexpected_code".into());
    *fixture.script.stream_content_type.lock().unwrap() = Some(String::new());
    for code in ["server_error", "subscription_sharing_usage_limit_exceeded", "private-unknown-code"] {
        fixture.script.streams.lock().unwrap().push_back(
            object(vec![(
                "error",
                object(vec![("code", text(code)), ("message", text("private-error-message"))]),
            )])
            .to_text(),
        );
        let failure = match try_begin_stream(&fixture, &connection) {
            Ok(_) => panic!("a missing media type must not begin a generation"),
            Err(failure) => failure,
        };
        assert_eq!(failure.kind, FailureKind::UnexpectedContentType);
        assert_eq!(failure.http_status, Some(200));
        assert_eq!(failure.request_id.as_deref(), Some("req_fixture_unexpected_code"));
        assert_eq!(failure.provider_code.as_deref(), (code != "private-unknown-code").then_some(code));
        let safe = format!("{failure:?}");
        assert!(!safe.contains("private-error-message"));
        assert!(!safe.contains("private-unknown-code"));
    }
}

#[test]
fn unexpected_content_reads_at_most_one_bounded_prefix_and_keeps_protocol_failure() {
    struct Body {
        bytes: Vec<u8>,
        chunk: usize,
        failed: bool,
        reads: Arc<Mutex<Vec<usize>>>,
    }
    impl Read for Body {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            self.reads.lock().unwrap().push(buffer.len());
            if self.failed {
                return Err(std::io::Error::other("private-read-error"));
            }
            let count = buffer.len().min(self.chunk).min(self.bytes.len());
            buffer[..count].copy_from_slice(&self.bytes[..count]);
            self.bytes.drain(..count);
            Ok(count)
        }
    }
    let fixture = Fixture::new();
    let connection = fixture.connected();
    *fixture.script.stream_content_type.lock().unwrap() = Some(String::new());
    for (bytes, chunk, failed) in [
        (vec![b'x'; 8192], usize::MAX, false),
        (vec![b' '; 8192], usize::MAX, false),
        (b"{\"error\":{\"code\":\"server_error\"}}".to_vec(), 12, false),
        (b"data: private-sse-body\n\n".to_vec(), usize::MAX, false),
        (b"<html>private-html-body</html>".to_vec(), usize::MAX, false),
        (Vec::new(), usize::MAX, false),
        (Vec::new(), usize::MAX, true),
    ] {
        let malformed_sse = bytes.starts_with(b"data:");
        let reads = Arc::new(Mutex::new(Vec::new()));
        fixture.script.streams.lock().unwrap().push_back(String::new());
        *fixture.script.stream_body.lock().unwrap() =
            Some(Box::new(Body { bytes, chunk, failed, reads: reads.clone() }));
        let failure = match try_begin_stream(&fixture, &connection) {
            // Recognizing SSE framing never accepts its malformed JSON payload.
            Ok(mut stream) if malformed_sse => stream.next().unwrap_err(),
            Ok(_) => panic!("non-SSE body sniffing must not accept a missing media type"),
            Err(failure) => failure,
        };
        assert_eq!(
            failure.kind,
            if malformed_sse { FailureKind::Network } else { FailureKind::UnexpectedContentType }
        );
        assert_eq!(failure.http_status, Some(200));
        assert_eq!(failure.provider_code, None);
        assert_eq!(*reads.lock().unwrap(), vec![4096]);
        assert!(!format!("{failure:?}").contains("private-"));
    }
}

#[test]
fn malformed_completed_envelopes_are_distinct_from_explicit_provider_failures() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    *fixture.script.stream_request_id.lock().unwrap() = Some("req_fixture_malformed_completed".into());
    let responses = [
        None,
        Some(Json::Null),
        Some(object(vec![("status", text("failed")), ("output", Json::Array(Vec::new()))])),
        Some(object(vec![("status", text("completed"))])),
        Some(object(vec![
            ("status", text("completed")),
            ("output", object(vec![("private-completed-detail", text("private-value"))])),
        ])),
    ];
    for response in responses {
        let mut fields = vec![("type", text("response.completed"))];
        if let Some(response) = response {
            fields.push(("response", response));
        }
        fixture.script.streams.lock().unwrap().push_back(event_stream(object(fields)));
        let mut transport = begin_stream(&fixture, &connection);
        let failure = transport.next().unwrap_err();
        assert_eq!(format!("{:?}", failure.kind), "MalformedResponse");
        assert_eq!(failure.http_status, Some(200));
        assert_eq!(failure.request_id.as_deref(), Some("req_fixture_malformed_completed"));
        assert_eq!(failure.provider_code, None, "local protocol classification is not a provider code");
        let safe = format!("{failure:?}");
        assert!(!safe.contains("private-completed-detail"));
        assert!(!safe.contains("private-value"));
    }
}

#[test]
fn the_documented_server_error_keeps_its_code_without_private_response_details() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    fixture.script.streams.lock().unwrap().push_back(event_stream(object(vec![
        ("type", text("response.failed")),
        (
            "response",
            object(vec![
                ("status", text("failed")),
                (
                    "error",
                    object(vec![
                        ("code", text("server_error")),
                        ("message", text("private-model-failure-detail")),
                    ]),
                ),
            ]),
        ),
    ])));
    let mut transport = begin_stream(&fixture, &connection);
    let failure = transport.next().unwrap_err();
    assert_eq!(failure.kind, FailureKind::ProviderFailure);
    assert_eq!(failure.provider_code.as_deref(), Some("server_error"));
    assert_eq!(failure.http_status, Some(200));
    assert!(!format!("{failure:?}").contains("private-model-failure-detail"));
}

#[test]
fn top_level_sse_error_is_a_provider_failure_without_retaining_unknown_secrets() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    *fixture.script.stream_request_id.lock().unwrap() = Some("req_fixture_error".into());
    for (code, kind, retained) in [
        ("rate_limit_exceeded", "Quota", Some("rate_limit_exceeded")),
        ("fixture-token-secret", "ProviderFailure", None),
        ("rate_limit_exceeded-fixture-token-secret", "ProviderFailure", None),
        ("fixture-token-secret\n", "ProviderFailure", None),
    ] {
        fixture.script.streams.lock().unwrap().push_back(event_stream(object(vec![
            ("type", text("error")),
            ("code", text(code)),
            ("message", text("private-fixture-message")),
            ("param", text("private-fixture-param")),
        ])));
        let mut transport = begin_stream(&fixture, &connection);
        let failure = transport.next().unwrap_err();
        assert_eq!(format!("{:?}", failure.kind), kind);
        assert_eq!(failure.provider_code.as_deref(), retained);
        assert_eq!(failure.http_status, Some(200));
        assert_eq!(failure.request_id.as_deref(), Some("req_fixture_error"));
        let safe = format!("{failure:?}");
        for secret in ["fixture-token-secret", "private-fixture-message", "private-fixture-param"] {
            assert!(!safe.contains(secret));
        }
    }
}

#[test]
fn an_incomplete_response_is_distinct_from_an_interrupted_stream() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    *fixture.script.stream_request_id.lock().unwrap() = Some("req_fixture_incomplete".into());
    fixture.script.streams.lock().unwrap().push_back(event_stream(object(vec![
        ("type", text("response.incomplete")),
        (
            "response",
            object(vec![
                ("status", text("incomplete")),
                ("error", Json::Null),
                ("incomplete_details", object(vec![("reason", text("max_output_tokens"))])),
            ]),
        ),
    ])));
    let mut transport = begin_stream(&fixture, &connection);
    let failure = transport.next().unwrap_err();
    assert_eq!(format!("{:?}", failure.kind), "IncompleteResponse");
    assert_eq!(failure.http_status, Some(200));
    assert_eq!(failure.request_id.as_deref(), Some("req_fixture_incomplete"));
    assert_eq!(failure.provider_code, None);
}

#[test]
fn true_stream_eof_keeps_the_real_http_status_and_request_id() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    *fixture.script.stream_request_id.lock().unwrap() = Some("req_fixture_eof".into());
    fixture.script.streams.lock().unwrap().push_back(event_stream(object(vec![
        ("type", text("response.created")),
        ("response", object(vec![("status", text("in_progress"))])),
    ])));
    let mut transport = begin_stream(&fixture, &connection);
    let failure = transport.next().unwrap_err();
    assert_eq!(failure.kind, FailureKind::InterruptedStream);
    assert_eq!(failure.http_status, Some(200));
    assert_eq!(failure.request_id.as_deref(), Some("req_fixture_eof"));
    assert_eq!(failure.provider_code, None);
}

fn usage_response(output: Vec<Json>, usage: Option<Json>) -> String {
    let mut response = vec![("status", text("completed")), ("output", Json::Array(output))];
    if let Some(usage) = usage {
        response.push(("usage", usage));
    }
    event_stream(object(vec![("type", text("response.completed")), ("response", object(response))]))
}

fn usage_report(input: u64, output: u64, cached: u64, writes: u64, reasoning: u64) -> Json {
    object(vec![
        ("input_tokens", number(input)),
        ("output_tokens", number(output)),
        ("total_tokens", number(input + output)),
        (
            "input_tokens_details",
            object(vec![("cached_tokens", number(cached)), ("cache_write_tokens", number(writes))]),
        ),
        ("output_tokens_details", object(vec![("reasoning_tokens", number(reasoning))])),
        ("private-metadata", text("private-provider-marker")),
    ])
}

fn usage_job(fixture: &Fixture, connection: &str) -> Json {
    let mut transport = fixture.adapter.transport(OWNER, connection).unwrap();
    let jobs =
        crate::ai::Jobs::new(crate::ai::Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 })
            .unwrap();
    let scope = crate::ai::Scope::authenticated(OWNER, "usage-editor").unwrap();
    let request = crate::ai::Start {
        live: false,
        connection: connection.into(),
        model: "listed-model".into(),
        prompt: "private-designer-marker".into(),
        live_revision: "human-1".into(),
        files: object(vec![
            (
                "package.dsn",
                text(
                    "desen 1\n\npackage fixture/usage\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
                ),
            ),
            (
                "pages/home.dsn",
                text(
                    "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  content.text.value: \"Before\"\n",
                ),
            ),
        ]),
        page: Some("pages/home.dsn".into()),
        selection: Some("pages/home.dsn#home".into()),
        scope: desen_agent::context::scope(desen_core::authoring::ScopeMode::Existing, Vec::new()).unwrap(),
    };
    let queued = jobs.start(&scope, request, &mut *transport).unwrap();
    let status = jobs.run(&scope, &queued.id, "human-1", &mut *transport).unwrap();
    crate::ai::http::test_status_json(status)
}

fn assistant_message(value: &str) -> Json {
    object(vec![
        ("type", text("message")),
        ("role", text("assistant")),
        (
            "content",
            Json::Array(vec![
                object(vec![("type", text("output_text")), ("text", text(value))]),
                object(vec![("type", text("refusal")), ("refusal", text("not assistant text"))]),
            ]),
        ),
    ])
}

#[test]
fn finalized_assistant_text_reaches_progress_once_independently_of_stream_fragments() {
    for fragments in [0, 64] {
        let fixture = Fixture::new();
        let connection = fixture.connected();
        let mut wire = String::new();
        for _ in 0..fragments {
            wire.push_str(&event_stream(object(vec![
                ("type", text("response.output_text.delta")),
                ("delta", text("not a finalized message")),
            ])));
        }
        wire.push_str(&terminal(vec![
            object(vec![("type", text("reasoning")), ("encrypted_content", text("not assistant text"))]),
            item_field(&assistant_message("not assistant text"), "role", text("user")),
            assistant_message("Real assistant text ç😀"),
        ]));
        fixture.script.streams.lock().unwrap().push_back(wire);
        let mut transport = begin_stream(&fixture, &connection);
        assert!(
            matches!(transport.next().unwrap(), Some(ProviderEvent::Progress(value)) if value == "Real assistant text ç😀")
        );
        assert!(matches!(transport.next().unwrap(), Some(ProviderEvent::Completed)));
        assert_eq!(
            fixture.script.calls.lock().unwrap().iter().filter(|r| r.url == network::RESPONSES).count(),
            1,
            "text-only completion must not open a new model turn"
        );
    }
}

#[test]
fn finalized_assistant_text_rejects_unfinished_or_malformed_message_items() {
    for (item, expected) in [
        (
            item_field(&assistant_message("Unfinished"), "status", text("incomplete")),
            FailureKind::InvalidProposal,
        ),
        (
            item_field(&assistant_message("Unfinished"), "status", text("in_progress")),
            FailureKind::InvalidProposal,
        ),
        (item_field(&assistant_message("Malformed"), "content", Json::Null), FailureKind::MalformedResponse),
        (
            item_field(
                &assistant_message("Malformed"),
                "content",
                Json::Array(vec![object(vec![("type", text("output_text")), ("text", number(5))])]),
            ),
            FailureKind::MalformedResponse,
        ),
    ] {
        let fixture = Fixture::new();
        let connection = fixture.connected();
        fixture.script.streams.lock().unwrap().push_back(terminal(vec![item]));
        let mut transport = begin_stream(&fixture, &connection);
        let failure = match transport.next() {
            Err(failure) => failure,
            Ok(_) => panic!("invalid assistant message must not produce progress or completion"),
        };
        assert_eq!(failure.kind, expected);
    }
}

#[test]
fn finalized_assistant_messages_survive_real_tool_work_in_the_job_transcript() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    fixture.script.streams.lock().unwrap().extend([
        usage_response(vec![assistant_message("Working on the document"), usage_apply()], None),
        usage_response(vec![assistant_message("The document was updated")], None),
    ]);
    let status = usage_job(&fixture, &connection);
    assert_eq!(status.get("phase"), Some(&text("completed")));
    let Some(Json::Array(entries)) = status.get("transcript") else { panic!("real job transcript") };
    let progress: Vec<_> = entries
        .iter()
        .filter(|entry| entry.get("kind") == Some(&text("progress")))
        .map(|entry| entry.get("text").unwrap().clone())
        .collect();
    assert_eq!(progress, vec![text("Working on the document"), text("The document was updated")]);
    assert!(
        status.get("proposal").is_some_and(|p| p.get("commands").is_some()),
        "the ordinary accepted tool proposal is retained"
    );
    assert!(!status.to_text().contains("not assistant text"));
}

fn usage_apply() -> Json {
    custom_raw_call(
        "private-usage-call",
        "{\"api\":1,\"method\":\"apply\",\"expected_revision\":\"2\",\"commands\":[{\"op\":\"set\",\"target\":\"pages/home.dsn#home@content.text.value\",\"value\":\"After\"}]}",
    )
}

#[test]
fn measured_usage_sums_actual_response_turns_without_counting_cached_tokens_twice() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    fixture.script.streams.lock().unwrap().extend([
        usage_response(vec![usage_apply()], Some(usage_report(100, 20, 60, 10, 5))),
        usage_response(vec![], Some(usage_report(40, 10, 20, 0, 2))),
    ]);
    let status = usage_job(&fixture, &connection);
    assert_eq!(status.get("phase"), Some(&text("completed")));
    let usage = status.get("usage").expect("Real response usage must reach the job status");
    assert_eq!(usage.get("availability"), Some(&text("available")));
    for (key, expected) in [
        ("input-tokens", 140),
        ("uncached-input-tokens", 50),
        ("output-tokens", 30),
        ("cache-read-tokens", 80),
        ("cache-write-tokens", 10),
        ("reasoning-tokens", 7),
        ("total-tokens", 170),
    ] {
        assert_eq!(usage.get(key), Some(&number(expected)), "{key}");
    }
    assert!(!usage.to_text().contains("private-"));
    assert_eq!(
        fixture
            .script
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request.url == network::RESPONSES)
            .count(),
        2
    );
}

#[test]
fn measured_usage_keeps_reported_turns_partial_after_eof_failure_or_missing_metadata() {
    for kind in ["eof", "failed", "malformed", "absent"] {
        let fixture = Fixture::new();
        let connection = fixture.connected();
        let second = match kind {
            "eof" => String::new(),
            "failed" => event_stream(object(vec![
                ("type", text("response.failed")),
                (
                    "response",
                    object(vec![
                        ("status", text("failed")),
                        (
                            "error",
                            object(vec![
                                ("code", text("server_error")),
                                ("message", text("private-error-marker")),
                            ]),
                        ),
                        ("usage", usage_report(40, 3, 20, 0, 1)),
                    ]),
                ),
            ])),
            "malformed" => usage_response(
                vec![],
                Some(object(vec![
                    ("input_tokens", Json::Number(-1.0)),
                    ("output_tokens", number(10)),
                    ("total_tokens", number(9)),
                ])),
            ),
            _ => usage_response(vec![], None),
        };
        fixture
            .script
            .streams
            .lock()
            .unwrap()
            .extend([usage_response(vec![usage_apply()], Some(usage_report(100, 20, 60, 10, 5))), second]);
        let status = usage_job(&fixture, &connection);
        assert_eq!(
            status.get("phase"),
            Some(&text(if matches!(kind, "eof" | "failed") { "failed" } else { "completed" }))
        );
        let usage = status.get("usage").expect("Failed jobs retain real reported usage");
        assert_eq!(usage.get("availability"), Some(&text("partial")), "{kind}");
        assert_eq!(usage.get("input-tokens"), Some(&number(if kind == "failed" { 140 } else { 100 })));
        assert_eq!(usage.get("output-tokens"), Some(&number(if kind == "failed" { 23 } else { 20 })));
        assert!(!usage.to_text().contains("private-"));
    }
}

#[test]
fn account_quota_unavailable_preserves_connection_without_request() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let label = fixture.adapter.0.store.state.lock().unwrap().registration.as_ref().unwrap().label.clone();
    let requests = fixture.script.calls.lock().unwrap().len();
    let stored = std::fs::read(fixture.root.join("connection.json")).unwrap();
    let result = fixture.adapter.quotas(&context());
    assert!(result.is_ok(), "the real connected account must be reported without inventing quota data");
    let rows = result.unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.provider, Provider::ChatGpt);
    assert_eq!(row.connection.as_deref(), Some(connection.as_str()));
    assert_eq!(row.label, label);
    assert!(row.bucket.is_none());
    assert!(row.source.is_none());
    assert!(row.observed_at_ms.is_none());
    assert!(row.windows.is_empty(), "unavailable quota is not a reported zero or a reset estimate");
    let failure = row.failure.as_ref().expect("quota is explicitly unavailable");
    assert_eq!(failure.kind, FailureKind::Unconfigured);
    assert_eq!(failure.provider_code.as_deref(), Some("quota-query-unavailable"));
    assert!(failure.http_status.is_none());
    assert!(failure.request_id.is_none());
    assert_eq!(
        fixture.script.calls.lock().unwrap().len(),
        requests,
        "no catalog, quota, refresh or inference request"
    );
    assert_eq!(std::fs::read(fixture.root.join("connection.json")).unwrap(), stored);

    let empty = Fixture::new();
    assert!(empty.adapter.quotas(&context()).unwrap().is_empty(), "no invented connection before sign-in");
    assert!(empty.script.calls.lock().unwrap().is_empty());
}

#[test]
fn account_quota_rejects_foreign_cancelled_and_expired_auth_without_request() {
    let fixture = Fixture::new();
    fixture.connected();
    let requests = fixture.script.calls.lock().unwrap().len();
    let stored = std::fs::read(fixture.root.join("connection.json")).unwrap();
    let mut foreign = context();
    foreign.account = "ffffffffffffffffffffffffffffffff".into();
    let cancelled = context();
    cancelled.cancelled.store(true, Ordering::Release);
    let mut expired = context();
    expired.deadline = Instant::now();
    for (context, expected) in [
        (foreign, FailureKind::Missing),
        (cancelled, FailureKind::Reauthentication),
        (expired, FailureKind::Reauthentication),
    ] {
        let failure =
            fixture.adapter.quotas(&context).expect_err("unauthorized quota metadata is not exposed");
        assert_eq!(failure.kind, expected);
        assert!(failure.provider_code.is_none());
        assert!(failure.http_status.is_none());
        assert!(failure.request_id.is_none());
    }
    assert_eq!(fixture.script.calls.lock().unwrap().len(), requests);
    assert_eq!(std::fs::read(fixture.root.join("connection.json")).unwrap(), stored);
}

#[test]
fn quota_rows_revoked_while_another_provider_waits_are_omitted() {
    struct FastQuota {
        adapter: ChatGpt,
        returned: mpsc::Sender<()>,
    }
    impl Factory for FastQuota {
        fn providers(&self, _: &str) -> Result<Vec<ProviderStatus>, Failure> {
            Ok(Vec::new())
        }
        fn transport(&self, _: &str, _: &str) -> Result<Box<dyn Transport + Send>, Failure> {
            Err(fail(FailureKind::Unconfigured))
        }
        fn quotas(&self, context: &AuthContext) -> Result<Vec<crate::ai::quota::Account>, Failure> {
            let rows = self.adapter.quotas(context)?;
            self.returned.send(()).unwrap();
            Ok(rows)
        }
    }
    struct WaitingQuota {
        entered: mpsc::Sender<()>,
        release: Mutex<mpsc::Receiver<()>>,
    }
    impl Factory for WaitingQuota {
        fn providers(&self, _: &str) -> Result<Vec<ProviderStatus>, Failure> {
            Ok(Vec::new())
        }
        fn transport(&self, _: &str, _: &str) -> Result<Box<dyn Transport + Send>, Failure> {
            Err(fail(FailureKind::Unconfigured))
        }
        fn quotas(&self, context: &AuthContext) -> Result<Vec<crate::ai::quota::Account>, Failure> {
            context.require_active()?;
            self.entered.send(()).unwrap();
            self.release.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap();
            context.require_active()?;
            Ok(vec![crate::ai::quota::unavailable(Provider::Claude, fail(FailureKind::Unconfigured))])
        }
    }

    let fixture = Fixture::new();
    let connection = fixture.connected();
    let (returned, fast) = mpsc::channel();
    let (entered, waiting) = mpsc::channel();
    let (release, released) = mpsc::channel();
    let providers = crate::ai::providers::Providers::new(
        Some(Arc::new(FastQuota { adapter: fixture.adapter.clone(), returned })),
        Some(Arc::new(WaitingQuota { entered, release: Mutex::new(released) })),
    );
    let query = std::thread::spawn(move || providers.quotas(&context()).unwrap());
    fast.recv_timeout(Duration::from_secs(5)).unwrap();
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    fixture.adapter.disconnect(OWNER, &connection).unwrap();
    release.send(()).unwrap();
    let Json::Array(rows) = crate::ai::quota::json(query.join().unwrap(), 1 << 20).unwrap() else {
        panic!("quota JSON is an array")
    };
    assert!(
        !rows.iter().any(|row| row.get("connection") == Some(&text(&connection))),
        "the completed disconnect must remove the fast provider's row after the slow provider returns"
    );
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("provider"), Some(&text("claude")));
    assert!(
        fixture
            .script
            .calls
            .lock()
            .unwrap()
            .iter()
            .all(|request| { request.url != network::MODELS && request.url != network::RESPONSES }),
        "composition and disconnect never start catalog or inference calls"
    );
}

#[test]
fn catalog_rows_revoked_while_another_provider_waits_are_omitted_from_http() {
    struct FastCatalog {
        adapter: ChatGpt,
        returned: mpsc::Sender<()>,
    }
    impl Factory for FastCatalog {
        fn providers(&self, _: &str) -> Result<Vec<ProviderStatus>, Failure> {
            Ok(Vec::new())
        }
        fn transport(&self, _: &str, _: &str) -> Result<Box<dyn Transport + Send>, Failure> {
            Err(fail(FailureKind::Unconfigured))
        }
        fn connections(&self, account: &str) -> Result<Vec<Connection>, Failure> {
            let rows = self.adapter.connections(account)?;
            self.returned.send(()).unwrap();
            Ok(rows)
        }
    }
    struct WaitingCatalog {
        entered: mpsc::Sender<()>,
        release: Mutex<mpsc::Receiver<()>>,
    }
    impl Factory for WaitingCatalog {
        fn providers(&self, _: &str) -> Result<Vec<ProviderStatus>, Failure> {
            Ok(Vec::new())
        }
        fn transport(&self, _: &str, _: &str) -> Result<Box<dyn Transport + Send>, Failure> {
            Err(fail(FailureKind::Unconfigured))
        }
        fn connections(&self, _: &str) -> Result<Vec<Connection>, Failure> {
            self.entered.send(()).unwrap();
            self.release.lock().unwrap().recv().unwrap();
            Ok(Vec::new())
        }
    }
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let (returned, fast) = mpsc::channel();
    let (entered, waiting) = mpsc::channel();
    let (release, released) = mpsc::channel();
    let providers = crate::ai::providers::Providers::new(
        Some(Arc::new(FastCatalog { adapter: fixture.adapter.clone(), returned })),
        Some(Arc::new(WaitingCatalog { entered, release: Mutex::new(released) })),
    );
    let backend = crate::ai::http::Backend::new(
        crate::ai::Limits { jobs: 2, jobs_per_scope: 2, steps: 32, bytes: 2 << 20 },
        crate::ai::http::EditorLimits {
            contexts: 2,
            contexts_per_session: 2,
            lease: Duration::from_secs(30),
        },
        Arc::new(providers),
    )
    .unwrap();
    let query = std::thread::spawn(move || {
        let request = crate::http::Request {
            method: "GET".into(),
            target: "/ai/connections".into(),
            headers: std::collections::BTreeMap::new(),
            body: Vec::new(),
            peer: None,
        };
        backend
            .handle(
                OWNER,
                "device-one",
                Arc::new(AtomicBool::new(false)),
                Instant::now() + Duration::from_secs(5),
                &request,
                "/ai/connections",
            )
            .unwrap_or_else(|reply| reply)
    });
    fast.recv_timeout(Duration::from_secs(5)).unwrap();
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    fixture.adapter.disconnect(OWNER, &connection).unwrap();
    release.send(()).unwrap();
    let reply = query.join().unwrap();
    assert_eq!(reply.status, 200);
    let rows = desen_core::base::json::parse_bytes(&reply.body).unwrap();
    assert_eq!(rows, Json::Array(Vec::new()), "disconnect completed before the HTTP catalog was published");
}

#[test]
fn repeated_authorization_reuses_the_admitted_model_without_another_catalog_request() {
    let fixture = Fixture::new();
    let connection = fixture.connected();
    let mut transport = fixture.adapter.transport(OWNER, &connection).unwrap();
    transport.authorize(OWNER, &connection, "listed-model").unwrap();
    let calls = fixture.script.calls.lock().unwrap().len();
    transport.authorize(OWNER, &connection, "listed-model").unwrap();
    assert_eq!(fixture.script.calls.lock().unwrap().len(), calls, "the worker must reuse the admitted model");
    fixture.adapter.disconnect(OWNER, &connection).unwrap();
    let after_disconnect = fixture.script.calls.lock().unwrap().len();
    assert!(transport.authorize(OWNER, &connection, "listed-model").is_err());
    assert_eq!(
        fixture.script.calls.lock().unwrap().len(),
        after_disconnect,
        "revoked metadata must not start I/O"
    );
}
