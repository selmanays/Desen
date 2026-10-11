//! The designed App sends account saves and history acts through normal HTTP.
//! Held responses exercise durable receipts without changing authored state.
use super::*;
use desen_core::base::{
    archive::{Archive, Entry},
    json::{self, Json},
};
use desen_core::value::Value;
use desen_frame::{HttpBody, HttpMethod, HttpRequest, Request, Response, ResponsePart, StoreOperation};

const SAVE: &str = "sidebar/project-panel/storage-actions/save";
const HISTORY: &str = "sidebar/project-panel/storage-actions/history";
const EXPORT: &str = "sidebar/project-panel/storage-actions/export";

fn project() -> Vec<u8> {
    Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/chosen\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        },
        Entry {
            path: "pages/home.dsn".into(),
            bytes: b"page home\n\nthing card\n  geometry.size: 80\n  appearance.fill.color: #123456\n"
                .to_vec(),
        },
    ])
    .unwrap()
    .to_bytes()
}

fn start() -> Direct {
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    p.open_project(&project());
    p
}

fn click(p: &mut Direct, path: &str) -> desen_frame::TickOutput {
    let button = part(p, path);
    p.reveal_sidebar_control(button);
    let (x, y) = p.center(button);
    p.click(x, y)
}

fn request(out: &desen_frame::TickOutput, method: HttpMethod, suffix: &str) -> HttpRequest {
    out.requests
        .iter()
        .find_map(|request| match request {
            Request::Http(request) if request.method == method && request.url.ends_with(suffix) => {
                Some(request.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected {method:?} {suffix}, got {:?}", out.requests))
}

fn body(request: &HttpRequest) -> Json {
    let Some(HttpBody::Bytes(bytes)) = &request.body else { panic!("JSON request body") };
    json::parse_bytes(bytes).unwrap()
}

fn field(p: &mut Direct, field: &str) -> String {
    let Some(Value::Record(project)) = p.engine.state(ROOT, "cloud") else { panic!("an account project") };
    let Some(Value::Text(value)) = project.get(field) else { panic!("project field {field}") };
    value.to_string()
}

fn status(p: &Direct) -> String {
    p.tree().node(&format!("{EDITOR_ROOT}/project-controls/save-status")).name.clone()
}

fn answer(p: &mut Direct, responses: Vec<Response>) -> desen_frame::TickOutput {
    for response in responses {
        p.t += 1.0;
        p.engine.send(Message { t: p.t, body: MessageBody::Response(response) });
    }
    p.tick()
}

fn add(p: &mut Direct, id: &str) -> HttpRequest {
    let out = click(p, "sidebar/layers-panel/add-root");
    if out.requests.iter().any(|r| matches!(r, Request::Http(r) if r.method == HttpMethod::Put)) {
        return request(&out, HttpMethod::Put, &format!("/projects/{id}"));
    }
    p.t += 550.0;
    request(&p.tick(), HttpMethod::Put, &format!("/projects/{id}"))
}

#[test]
fn one_open_action_imports_plain_folders_into_the_authenticated_account() {
    let mut p = Direct::launch_blank_in(archive(), Vec::new(), environment());
    let button = p.named_control("button", "Open project");
    let (x, y) = p.center(button);
    let out = p.click(x, y);
    let id = out
        .requests
        .iter()
        .find_map(|r| match r {
            Request::Store { id, operation: StoreOperation::Open, .. } => Some(*id),
            _ => None,
        })
        .expect("normal folder chooser");
    p.project_reply(support::project::open_reply(id, &project()));
    assert_eq!(open_page(&p), "pages/home.dsn");
    assert_eq!(layer_names(&p), ["card"]);
    assert_eq!(status(&p), "Saved");
    assert_eq!(p.engine.state(ROOT, "savedDocument"), p.engine.state(ROOT, "document"));
    let project_id = field(&mut p, "id");
    let cloud = p.cloud.as_mut().unwrap();
    assert!(cloud.requests.iter().any(|r| r.method == HttpMethod::Post && r.url.ends_with("/projects")));
    let history = cloud.api("GET", &format!("/app/v1/projects/{project_id}/history"), Json::Null);
    let Json::Array(rows) = json::parse_bytes(&history.body).unwrap() else { panic!("durable history") };
    assert_eq!(rows.len(), 1, "import starts account history rather than inventing folder revisions");
}

#[test]
fn saving_a_project_sends_canonical_files_and_waits_for_the_durable_receipt() {
    let mut p = start();
    let id = field(&mut p, "id");
    let before = field(&mut p, "revision");
    let saved = p.engine.state(ROOT, "savedDocument").unwrap();
    let mut cloud = p.cloud.take().unwrap();
    let saving = add(&mut p, &id);
    assert!(
        p.tree()
            .node(&control_identity(EXPORT))
            .states
            .iter()
            .any(|(name, value)| name == "disabled" && value == "true"),
        "export waits for the durable snapshot"
    );
    let input = body(&saving);
    assert_eq!(input.get("revision"), Some(&Json::String(before.clone())));
    let source = input.get("files").unwrap().get("source").unwrap();
    let Json::Object(files) = source else { panic!("source files") };
    assert_eq!(
        files.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(),
        ["package.dsn", "pages/home.dsn"]
    );
    let written = files
        .iter()
        .map(|(path, value)| {
            let Json::String(text) = value else { panic!("source text") };
            let (parsed, _) = desen_core::syntax::parse_file(path, text.as_bytes());
            assert_eq!(
                text,
                &desen_core::syntax::format_file(&parsed.unwrap()).unwrap(),
                "{path} is canonical"
            );
            (path.clone(), text.as_bytes().to_vec())
        })
        .collect::<Vec<_>>();
    let (_, diagnostics) = desen_core::check::check_folder(&written, &[]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(status(&p), "Saving…");
    assert_eq!(field(&mut p, "revision"), before);
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(saved));
    answer(&mut p, cloud.respond(&saving));
    assert_eq!(status(&p), "Saved");
    assert_ne!(field(&mut p, "revision"), before);
    assert_eq!(p.engine.state(ROOT, "savedDocument"), p.engine.state(ROOT, "document"));
}

#[test]
fn autosaving_preserves_edits_made_while_the_previous_snapshot_is_writing() {
    let mut p = start();
    let id = field(&mut p, "id");
    let before = field(&mut p, "revision");
    let mut cloud = p.cloud.take().unwrap();
    let first_write = add(&mut p, &id);
    let first_document = p.engine.state(ROOT, "document").unwrap();
    assert_eq!(body(&first_write).get("revision"), Some(&Json::String(before)));
    let pending = p.engine.state(ROOT, "writing").unwrap();
    let later = click(&mut p, "sidebar/layers-panel/add-root");
    assert!(!later.requests.iter().any(|r| matches!(r, Request::Http(_))));
    let newer = p.engine.state(ROOT, "document").unwrap();
    assert_ne!(first_document, newer);
    assert_eq!(p.engine.state(ROOT, "writing"), Some(pending));
    let out = answer(&mut p, cloud.respond(&first_write));
    let second = field(&mut p, "revision");
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(first_document));
    assert_eq!(p.engine.state(ROOT, "document"), Some(newer.clone()));
    let next = if out.requests.iter().any(|r| matches!(r, Request::Http(r) if r.method == HttpMethod::Put)) {
        request(&out, HttpMethod::Put, &format!("/projects/{id}"))
    } else {
        p.t += 550.0;
        request(&p.tick(), HttpMethod::Put, &format!("/projects/{id}"))
    };
    assert_eq!(body(&next).get("revision"), Some(&Json::String(second)));
    answer(&mut p, cloud.respond(&next));
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(newer));
    assert_eq!(status(&p), "Saved");
}

#[test]
fn failed_and_conflicting_cloud_writes_keep_the_unsaved_draft_and_last_saved_head() {
    let mut p = start();
    let id = field(&mut p, "id");
    let before = field(&mut p, "revision");
    let saved = p.engine.state(ROOT, "savedDocument").unwrap();
    let _cloud = p.cloud.take().unwrap();
    let first = add(&mut p, &id);
    let document = p.engine.state(ROOT, "document").unwrap();
    answer(
        &mut p,
        vec![Response {
            request: first.id,
            part: ResponsePart::Error { reason: desen_frame::NetworkFailure::Network },
        }],
    );
    assert_eq!(p.engine.state(ROOT, "document"), Some(document));
    assert_eq!(field(&mut p, "revision"), before);
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(saved.clone()));
    let writing = request(&click(&mut p, SAVE), HttpMethod::Put, &format!("/projects/{id}"));
    answer(
        &mut p,
        vec![
            Response { request: writing.id, part: ResponsePart::Head { status: 409, headers: Vec::new() } },
            Response { request: writing.id, part: ResponsePart::End },
        ],
    );
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(saved));
    assert_eq!(field(&mut p, "revision"), before);
    assert_eq!(status(&p), "Save failed");
    p.t += 2000.0;
    assert!(
        !p.tick().requests.iter().any(|r| matches!(r, Request::Http(_))),
        "failed save cannot be treated as durable success"
    );
}

#[test]
fn project_history_is_a_designed_template_and_named_points_carry_the_entered_label() {
    let mut p = start();
    let id = field(&mut p, "id");
    let before = field(&mut p, "revision");
    click(&mut p, HISTORY);
    assert!(p.engine.find(&format!("{ROOT}/project-history")).is_some());
    p.save("app-project-history");
    let field = p.engine.find(&format!("{ROOT}/project-history/.name/text")).unwrap();
    p.commit(field, "Checkout complete");
    click(&mut p, "project-history/.checkpoint");
    assert_ne!(self::field(&mut p, "revision"), before);
    let history = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}/history"), Json::Null);
    let Json::Array(rows) = json::parse_bytes(&history.body).unwrap() else { panic!("history") };
    assert!(rows.iter().any(|row| row.get("label") == Some(&Json::String("Checkout complete".into()))));
}

#[test]
fn restoring_a_revision_keeps_the_current_head_and_creates_a_new_undoable_edit() {
    let mut p = start();
    let id = field(&mut p, "id");
    let initial = field(&mut p, "revision");
    let original = p.engine.state(EDITOR_ROOT, "document").unwrap();
    p.add_root("newer");
    click(&mut p, SAVE);
    let current = field(&mut p, "revision");
    let newer = p.engine.state(ROOT, "document").unwrap();
    click(&mut p, HISTORY);
    let mut cloud = p.cloud.take().unwrap();
    let reading = request(
        &click(&mut p, &format!("project-history/.revisions/revision{}/restore", key(&initial))),
        HttpMethod::Get,
        &format!("/revisions/{initial}"),
    );
    let out = answer(&mut p, cloud.respond(&reading));
    assert_eq!(field(&mut p, "revision"), current, "an old revision cannot move the durable head backward");
    assert_ne!(p.engine.state(ROOT, "document"), Some(newer.clone()));
    assert_eq!(
        p.engine.state(EDITOR_ROOT, "document"),
        Some(original),
        "restoring the original source replaces the private edited document"
    );
    assert_eq!(layer_names(&p), ["card"]);
    let writing = if out.requests.iter().any(|r| matches!(r, Request::Http(r) if r.method == HttpMethod::Put))
    {
        request(&out, HttpMethod::Put, &format!("/projects/{id}"))
    } else {
        p.t += 550.0;
        request(&p.tick(), HttpMethod::Put, &format!("/projects/{id}"))
    };
    assert_eq!(body(&writing).get("revision"), Some(&Json::String(current.clone())));
    answer(&mut p, cloud.respond(&writing));
    p.cloud = Some(cloud);
    assert_ne!(field(&mut p, "revision"), current);
    let history = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}/history"), Json::Null);
    let Json::Array(rows) = json::parse_bytes(&history.body).unwrap() else { panic!("history") };
    assert!(rows.len() >= 3);
    click(&mut p, "project-history/.header/close");
    p.show_example("pages/home.dsn#card");
    p.select_root_caption("pages/home.dsn#card");
    assert!(
        p.engine
            .focused()
            .and_then(|thing| p.engine.identity(thing))
            .is_some_and(|id| id.starts_with(EDITOR_ROOT)),
        "the visible canvas caption has editor focus"
    );
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(newer), "restoration is undoable in the session");
}

#[test]
fn opening_an_account_project_sets_a_fresh_session_baseline_and_preserves_its_durable_identity() {
    let mut p = start();
    p.add_root("older-session");
    click(&mut p, SAVE);
    p.open_project(&project());
    let opened = p.engine.state(ROOT, "document").unwrap();
    assert_eq!(
        p.engine.state(EDITOR_ROOT, "document"),
        Some(opened.clone()),
        "an identical-source opening applies a new session request"
    );
    assert_eq!(layer_names(&p), ["card"]);
    let id = field(&mut p, "id");
    assert_eq!(status(&p), "Saved");
    p.select_root_caption("pages/home.dsn#card");
    p.key_with("z", Modifiers { ctrl: true, ..Modifiers::default() });
    p.tick();
    assert_eq!(p.engine.state(ROOT, "document"), Some(opened), "undo stops at this opening");
    assert_eq!(field(&mut p, "id"), id);
}
