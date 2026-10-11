//! Publication selects a real immutable Cloud revision. The fixture backend
//! answers public HTTP messages; partial replies stay behind that boundary.
use super::*;
use desen_core::base::archive::{Archive, Entry};
use desen_core::base::json::{self, Json};
use desen_core::value::Value;
use desen_frame::{HttpBody, HttpMethod, HttpRequest, Request, Response, ResponsePart};
use desen_store::Files;

const ASSET: &[u8] = include_bytes!("../../../../crates/desen-render-cpu/tests/reference/rects.png");

fn project(valid: bool) -> Vec<u8> {
    let mut files = vec![
        (
            "package.dsn".into(),
            format!(
                "desen 1\n\npackage test/chosen\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: {}\n",
                if valid { "home" } else { "missing" }
            )
            .into_bytes(),
        ),
        (
            "pages/home.dsn".into(),
            b"page home\n\nthing home\n  geometry.size: 80\n  structure.screen: true\n".to_vec(),
        ),
        ("assets/images/proof.png".into(), ASSET.to_vec()),
    ];
    let (parsed, diagnostics) = desen_core::syntax::parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    for (path, text) in desen_core::syntax::format_package(&parsed.unwrap()) {
        files.iter_mut().find(|(file, _)| file == &path).unwrap().1 = text.into_bytes();
    }
    Archive::from_entries(files.into_iter().map(|(path, bytes)| Entry { path, bytes }).collect())
        .unwrap()
        .to_bytes()
}

fn start(valid: bool, registry: &str) -> Direct {
    let app = archive();
    let bindings = support::cloud::bindings(&app).expect("the App declares account contracts");
    let mut p = Direct::launch_blank_with_cloud(
        app,
        Vec::new(),
        environment(),
        Some(bindings),
        Some(support::cloud::Cloud::with_registry_url(registry)),
    );
    p.open_project(&project(valid));
    p
}

fn field(p: &mut Direct, name: &str) -> String {
    let Some(Value::Record(cloud)) = p.engine.state(ROOT, "cloud") else { panic!("a saved Cloud project") };
    let Some(Value::Text(value)) = cloud.get(name) else { panic!("Cloud field {name}") };
    value.to_string()
}

fn version(p: &mut Direct) -> Value {
    let mut value = p.engine.state(ROOT, "document").unwrap();
    for name in ["manifest", "options", "version", "value"] {
        let Value::Record(fields) = value else { panic!("record at {name}") };
        value = fields.get(name).unwrap().clone();
    }
    value
}

fn click(p: &mut Direct, path: &str) -> desen_frame::TickOutput {
    let button = part(p, path);
    p.reveal_sidebar_control(button);
    let (x, y) = p.center(button);
    p.click(x, y)
}

fn http(out: &desen_frame::TickOutput, method: HttpMethod, suffix: &str) -> HttpRequest {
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
    let Some(HttpBody::Bytes(bytes)) = &request.body else { panic!("ordinary JSON bytes") };
    json::parse_bytes(bytes).unwrap()
}

fn publication(p: &mut Direct, selected: &str) -> (HttpRequest, support::cloud::Cloud) {
    click(p, "sidebar/project-panel/publish");
    click(p, &format!("project-publish/.revisions/revision{}", key(selected)));
    assert_eq!(p.engine.state(ROOT, "publishRevision"), Some(Value::text(selected)));
    let cloud = p.cloud.take().unwrap();
    let out = click(p, "project-publish/.publish");
    let request = http(&out, HttpMethod::Post, "/publish");
    let id = field(p, "id");
    assert_eq!(request.url, format!("{}/app/v1/projects/{id}/publish", support::cloud::ORIGIN));
    assert!(request.cookies, "publication uses the authenticated session");
    assert_eq!(body(&request), Json::Object(vec![("revision".into(), Json::String(selected.into()))]));
    (request, cloud)
}

fn respond(p: &mut Direct, replies: impl IntoIterator<Item = Response>) -> desen_frame::TickOutput {
    for reply in replies {
        p.t += 1.0;
        p.engine.send(Message { t: p.t, body: MessageBody::Response(reply) });
    }
    p.tick()
}

fn reply_json(replies: &[Response]) -> Json {
    let bytes = replies
        .iter()
        .flat_map(|reply| match &reply.part {
            ResponsePart::Chunk { bytes } => bytes.clone(),
            _ => Vec::new(),
        })
        .collect::<Vec<_>>();
    json::parse_bytes(&bytes).unwrap()
}

fn snapshot(p: &mut Direct) -> Files {
    let id = field(p, "id");
    let reply = p.cloud.as_mut().unwrap().api("GET", &format!("/app/v1/projects/{id}"), Json::Null);
    assert_eq!(reply.status, 200);
    desen_app_server::decode_files(json::parse_bytes(&reply.body).unwrap().get("files").unwrap()).unwrap()
}

#[test]
fn the_public_registry_handoff_uses_the_npm_default_without_an_address_argument() {
    let mut p = start(true, "https://desen.run/");
    let selected = field(&mut p, "revision");
    let (request, mut cloud) = publication(&mut p, &selected);
    let replies = cloud.respond(&request);
    assert_eq!(reply_json(&replies).get("registry"), Some(&Json::String("https://desen.run/".into())));
    respond(&mut p, replies);
    let command = "desen pull test/chosen";
    assert_eq!(p.tree().node(&format!("{ROOT}/project-publish/.handoff/command/text")).name, command);
    let out = click(&mut p, "project-publish/.handoff/copy-command");
    assert!(out.requests.iter().any(|r| matches!(r, Request::ClipboardWrite { text } if text == command)));
}

#[test]
fn a_published_design_shows_and_copies_the_command_from_its_actual_registry_receipt() {
    let registry = "https://packages.example.com/team/";
    let mut p = start(true, registry);
    let selected = field(&mut p, "revision");
    let (request, mut cloud) = publication(&mut p, &selected);
    assert!(p.engine.find(&format!("{ROOT}/project-publish/.handoff")).is_none());
    let replies = cloud.respond(&request);
    assert_eq!(reply_json(&replies).get("registry"), Some(&Json::String(registry.into())));
    respond(&mut p, replies);
    let command = "desen pull test/chosen --registry \"https://packages.example.com/team/\"";
    assert_eq!(p.tree().node(&format!("{ROOT}/project-publish/.handoff/command/text")).name, command);
    let out = click(&mut p, "project-publish/.handoff/copy-command");
    assert!(out.requests.iter().any(|r| matches!(r, Request::ClipboardWrite { text } if text == command)));
}

#[test]
fn publishing_the_selected_saved_revision_preserves_actual_binary_file_bytes() {
    let mut p = start(true, "https://registry.fixture.test/");
    let first = field(&mut p, "revision");
    let initial = snapshot(&mut p);
    assert_eq!(initial.get("assets/images/proof.png").unwrap(), ASSET);
    p.add_root("later-only");
    click(&mut p, "sidebar/project-panel/storage-actions/save");
    let second = field(&mut p, "revision");
    assert_ne!(second, first);
    let current = p.engine.state(ROOT, "document").unwrap();
    let selection = p.engine.state(EDITOR_ROOT, "selection").unwrap();
    let (request, mut cloud) = publication(&mut p, &first);
    let replies = cloud.respond(&request);
    assert!(matches!(replies[0].part, ResponsePart::Head { status: 201, .. }));
    let receipt = reply_json(&replies);
    let published = desen_app_server::decode_files(receipt.get("files").unwrap()).unwrap();
    assert_eq!(published.get("assets/images/proof.png").unwrap(), ASSET);
    assert_eq!(
        published.get("pages/home.dsn"),
        initial.get("pages/home.dsn"),
        "the selected immutable revision supplies its source, rather than the current draft"
    );
    assert!(
        !String::from_utf8(published.get("pages/home.dsn").unwrap().clone()).unwrap().contains("later-only")
    );
    assert_eq!(version(&mut p), Value::text("0.0.0"));
    let waiting = respond(&mut p, replies[..2].iter().cloned());
    assert!(
        !waiting
            .requests
            .iter()
            .any(|request| matches!(request, Request::Http(request) if request.method == HttpMethod::Put))
    );
    assert_eq!(p.engine.state(ROOT, "document"), Some(current));
    assert_eq!(p.engine.state(ROOT, "published"), Some(Value::None));
    let out = respond(&mut p, replies[2..].iter().cloned());
    assert_eq!(
        p.engine.state(EDITOR_ROOT, "selection"),
        Some(selection),
        "publication keeps the current selection"
    );
    assert_eq!(p.engine.state(EDITOR_ROOT, "document"), p.engine.state(ROOT, "document"));
    assert_eq!(version(&mut p), Value::text("1.0.0"));
    assert!(matches!(p.engine.state(ROOT, "published"), Some(Value::Record(_))));
    assert_eq!(p.tree().node(&format!("{ROOT}/project-publish/.result")).name, "Published test/chosen@1.0.0");
    let id = field(&mut p, "id");
    let out = if out
        .requests
        .iter()
        .any(|r| matches!(r, Request::Http(request) if request.method == HttpMethod::Put))
    {
        out
    } else {
        p.t += 550.0;
        p.tick()
    };
    let updating = http(&out, HttpMethod::Put, &format!("/projects/{id}"));
    let request_body = body(&updating);
    assert_eq!(request_body.get("revision"), Some(&Json::String(second.clone())));
    let written = desen_app_server::decode_files(request_body.get("files").unwrap()).unwrap();
    let manifest = String::from_utf8(written.get("package.dsn").unwrap().clone()).unwrap();
    assert!(manifest.contains("version: \"1.0.0\""));
    assert!(manifest.contains("engine: \"1.0\""));
    assert!(
        String::from_utf8(written.get("pages/home.dsn").unwrap().clone()).unwrap().contains("later-only")
    );
    respond(&mut p, cloud.respond(&updating));
    assert_ne!(field(&mut p, "revision"), second);
    assert_eq!(p.engine.state(ROOT, "savedDocument"), p.engine.state(ROOT, "document"));
}

#[test]
fn a_publication_error_keeps_the_draft_and_saved_base_without_a_fake_receipt() {
    let mut p = start(false, "https://registry.fixture.test/");
    let selected = field(&mut p, "revision");
    let before = p.engine.state(ROOT, "document").unwrap();
    let saved = p.engine.state(ROOT, "savedDocument").unwrap();
    let (request, mut cloud) = publication(&mut p, &selected);
    let replies = cloud.respond(&request);
    assert!(matches!(replies[0].part, ResponsePart::Head { status: 422, .. }));
    let receipt = reply_json(&replies);
    let Some(Json::String(message)) = receipt.get("message") else { panic!("the actual backend failure") };
    let out = respond(&mut p, replies);
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(saved));
    assert_eq!(field(&mut p, "revision"), selected);
    assert_eq!(p.engine.state(ROOT, "published"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "publishError"), Some(Value::text(message)));
    assert_eq!(p.tree().node(&format!("{ROOT}/project-publish/.error")).name, *message);
    assert!(
        !out.requests
            .iter()
            .any(|request| matches!(request, Request::Http(request) if request.method == HttpMethod::Put))
    );
}
