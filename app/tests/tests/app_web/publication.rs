//! The designed publication flow reads a chosen durable revision, then uses
//! its ordinary contract binding. Fixtures answer only public shell messages.
use super::file_store::{add, click, end, files, read_result, receipt, request, save, source_archive};
use super::*;
use desen_core::base::archive::{Archive, Entry};
use desen_core::base::{
    base64,
    json::{self, Json},
    sha256,
};
use desen_core::value::Value;
use desen_frame::{
    HttpBody, HttpMethod, HttpRequest, ReplyValue, Request, Response, ResponsePart, StoreFile, StoreOperation,
};

const FIRST: &str = "r0000000000000001";
const SECOND: &str = "r0000000000000002";
const THIRD: &str = "r0000000000000003";
const BINDINGS: &[u8] = br#"{
  "desen": 1,
  "package": "desen/playground",
  "api": "http://127.0.0.1:8000",
  "actions": { "publish": {
    "post": "/v1/publications",
    "errors": { "invalid-design": [422], "unauthorized": [401] }
  } }
}"#;
const ASSET: &[u8] = include_bytes!("../../../../crates/desen-render-cpu/tests/reference/rects.png");

fn start() -> Direct {
    let source = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/chosen\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n"
                    .to_vec(),
        },
        Entry {
            path: "pages/home.dsn".into(),
            bytes: b"page home\n\nthing home\n  geometry.size: 80\n  structure.screen: true\n".to_vec(),
        },
        Entry { path: "assets/images/proof.png".into(), bytes: ASSET.to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut p =
        Direct::launch_blank_with_bindings(archive(), Vec::new(), environment(), Some(BINDINGS.to_vec()));
    p.open_project(&source);
    p
}

fn version(p: &mut Direct) -> Value {
    let mut value = p.engine.state(ROOT, "document").unwrap();
    for key in ["manifest", "options", "version", "value"] {
        let Value::Record(fields) = value else { panic!("record at {key}") };
        value = fields.get(key).unwrap().clone();
    }
    value
}

fn publication(p: &mut Direct, saved: &[StoreFile], selected: &str) -> HttpRequest {
    let listing = request(&click(p, "sidebar/project-panel/publish"), StoreOperation::History);
    let revisions = match p.engine.state(ROOT, "store") {
        Some(Value::Record(fields)) if fields.get("revision") == Some(&Value::text(SECOND)) => {
            vec![SECOND, FIRST]
        }
        _ => vec![FIRST],
    };
    end(
        p,
        &listing,
        ReplyValue::List(
            revisions
                .into_iter()
                .map(|revision| {
                    ReplyValue::Record(vec![
                        ("revision".into(), ReplyValue::Text(revision.into())),
                        ("time".into(), ReplyValue::Number(1700000000000.0)),
                        ("label".into(), ReplyValue::None),
                    ])
                })
                .collect(),
        ),
    );
    click(p, &format!("project-publish/.revisions/revision{}", key(selected)));
    assert_eq!(p.engine.state(ROOT, "publishRevision"), Some(Value::text(selected)));
    let reading = request(&click(p, "project-publish/.publish"), StoreOperation::Read);
    assert!(matches!(&reading, Request::Store { revision: Some(revision), .. } if revision == selected));
    let out = end(p, &reading, read_result(selected, &source_archive(saved)));
    out.requests
        .into_iter()
        .find_map(|request| match request {
            Request::Http(request) => Some(request),
            _ => None,
        })
        .expect("publication uses the ordinary HTTP binding")
}

fn respond(
    p: &mut Direct,
    request: &HttpRequest,
    parts: impl IntoIterator<Item = ResponsePart>,
) -> desen_frame::TickOutput {
    for part in parts {
        p.t += 1.0;
        p.engine
            .send(Message { t: p.t, body: MessageBody::Response(Response { request: request.id, part }) });
    }
    p.tick()
}

fn metadata(saved: &[StoreFile]) -> Vec<u8> {
    metadata_at(saved, "https://packages.example.com/team/")
}

fn metadata_at(saved: &[StoreFile], registry: &str) -> Vec<u8> {
    let published: Vec<_> = saved
        .iter()
        .map(|file| Entry {
            path: file.path.clone(),
            bytes: if file.path == "package.dsn" {
                String::from_utf8(file.bytes.clone()).unwrap().replace("\"0.0.0\"", "\"1.0.0\"").into_bytes()
            } else {
                file.bytes.clone()
            },
        })
        .collect();
    let archive = Archive::from_entries(published.clone()).unwrap().to_bytes();
    Json::Object(vec![
        ("identity".into(), Json::String("test/chosen".into())),
        ("version".into(), Json::String("1.0.0".into())),
        ("engine".into(), Json::String("1.0".into())),
        ("hash".into(), Json::String(sha256::to_hex(&sha256::sha256(&archive)))),
        ("registry".into(), Json::String(registry.into())),
        (
            "files".into(),
            Json::Object(
                published
                    .into_iter()
                    .map(|file| {
                        let name = file.path.rsplit('/').next().unwrap().to_owned();
                        let mime = if file.path.ends_with(".png") { "image/png" } else { "text/plain" };
                        (
                            file.path,
                            Json::Object(vec![
                                ("name".into(), Json::String(name)),
                                ("type".into(), Json::String(mime.into())),
                                ("data".into(), Json::String(base64::encode(&file.bytes))),
                            ]),
                        )
                    })
                    .collect(),
            ),
        ),
    ])
    .to_text()
    .into_bytes()
}

#[test]
fn the_public_registry_handoff_uses_the_npm_default_without_an_address_argument() {
    let mut p = start();
    let created = save(&mut p);
    let http = publication(&mut p, &files(&created), FIRST);
    respond(
        &mut p,
        &http,
        [
            ResponsePart::Head { status: 201, headers: Vec::new() },
            ResponsePart::Chunk { bytes: metadata_at(&files(&created), "https://desen.run/") },
            ResponsePart::End,
        ],
    );
    let command = "desen pull test/chosen";
    assert_eq!(p.tree().node(&format!("{ROOT}/project-publish/.handoff/command/text")).name, command);
    let out = click(&mut p, "project-publish/.handoff/copy-command");
    assert!(out.requests.iter().any(|r| matches!(r, Request::ClipboardWrite { text } if text == command)));
}

#[test]
fn a_published_design_shows_and_copies_the_command_from_its_actual_registry_receipt() {
    let mut p = start();
    let created = save(&mut p);
    let http = publication(&mut p, &files(&created), FIRST);
    assert!(p.engine.find(&format!("{ROOT}/project-publish/.handoff")).is_none());
    respond(
        &mut p,
        &http,
        [
            ResponsePart::Head { status: 201, headers: Vec::new() },
            ResponsePart::Chunk { bytes: metadata(&files(&created)) },
            ResponsePart::End,
        ],
    );
    let command = "desen pull test/chosen --registry \"https://packages.example.com/team/\"";
    assert_eq!(p.tree().node(&format!("{ROOT}/project-publish/.handoff/command/text")).name, command,);
    let out = click(&mut p, "project-publish/.handoff/copy-command");
    assert!(
        out.requests
            .iter()
            .any(|request| { matches!(request, Request::ClipboardWrite { text } if text == command) })
    );
}

#[test]
fn publishing_reads_the_selected_saved_revision_and_sends_actual_binary_file_bytes() {
    let mut p = start();
    let initial = save(&mut p);
    let saved = files(&initial);
    assert_eq!(saved.iter().find(|file| file.path == "assets/images/proof.png").unwrap().bytes, ASSET);
    let writing = add(&mut p);
    end(&mut p, &writing, receipt(SECOND));
    let current = p.engine.state(ROOT, "document").unwrap();
    let http = publication(&mut p, &saved, FIRST);
    assert_eq!(http.method, HttpMethod::Post);
    assert_eq!(http.url, "http://127.0.0.1:8000/v1/publications");
    let Some(HttpBody::Bytes(body)) = &http.body else { panic!("JSON bytes") };
    let json = json::parse_bytes(body).unwrap();
    let Json::Object(encoded) = json.get("files").unwrap() else { panic!("file map") };
    assert_eq!(encoded.len(), saved.len());
    for file in &saved {
        let entry = json.get("files").unwrap().get(&file.path).unwrap();
        let Some(Json::String(data)) = entry.get("data") else { panic!("actual base64 bytes") };
        assert_eq!(
            base64::decode(data).unwrap(),
            file.bytes,
            "{} is the chosen immutable snapshot",
            file.path
        );
    }
    assert_eq!(version(&mut p), Value::text("0.0.0"));
    let waiting = respond(
        &mut p,
        &http,
        [
            ResponsePart::Head { status: 201, headers: Vec::new() },
            ResponsePart::Chunk { bytes: metadata(&saved) },
        ],
    );
    assert!(
        !waiting
            .requests
            .iter()
            .any(|request| matches!(request, Request::Store { operation: StoreOperation::Write, .. }))
    );
    assert_eq!(p.engine.state(ROOT, "document"), Some(current));
    assert_eq!(p.engine.state(ROOT, "published"), Some(Value::None));
    let out = respond(&mut p, &http, [ResponsePart::End]);
    assert_eq!(version(&mut p), Value::text("1.0.0"));
    assert!(matches!(p.engine.state(ROOT, "published"), Some(Value::Record(_))));
    assert_eq!(p.tree().node(&format!("{ROOT}/project-publish/.result")).name, "Published test/chosen@1.0.0");
    let out = if out
        .requests
        .iter()
        .any(|r| matches!(r, Request::Store { operation: StoreOperation::Write, .. }))
    {
        out
    } else {
        p.t += 550.0;
        p.tick()
    };
    let updating = request(&out, StoreOperation::Write);
    assert!(matches!(&updating, Request::Store { revision: Some(revision), .. } if revision == SECOND));
    let written = files(&updating);
    let manifest =
        String::from_utf8(written.iter().find(|file| file.path == "package.dsn").unwrap().bytes.clone())
            .unwrap();
    assert!(manifest.contains("version: \"1.0.0\""));
    assert!(manifest.contains("engine: \"1.0\""));
    end(&mut p, &updating, receipt(THIRD));
    assert_eq!(p.engine.state(ROOT, "savedDocument"), p.engine.state(ROOT, "document"));
}

#[test]
fn a_publication_error_keeps_the_draft_and_saved_base_without_a_fake_receipt() {
    let mut p = start();
    let created = save(&mut p);
    let before = p.engine.state(ROOT, "document").unwrap();
    let saved = p.engine.state(ROOT, "savedDocument").unwrap();
    let http = publication(&mut p, &files(&created), FIRST);
    let out = respond(
        &mut p,
        &http,
        [
            ResponsePart::Head { status: 422, headers: Vec::new() },
            ResponsePart::Chunk { bytes: br#"{"error":"design refused"}"#.to_vec() },
            ResponsePart::End,
        ],
    );
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
    assert_eq!(p.engine.state(ROOT, "savedDocument"), Some(saved));
    assert_eq!(p.engine.state(ROOT, "published"), Some(Value::None));
    assert_eq!(p.engine.state(ROOT, "publishError"), Some(Value::text("design refused")));
    assert_eq!(p.tree().node(&format!("{ROOT}/project-publish/.error")).name, "design refused");
    assert!(
        !out.requests
            .iter()
            .any(|request| matches!(request, Request::Store { operation: StoreOperation::Write, .. }))
    );
}
