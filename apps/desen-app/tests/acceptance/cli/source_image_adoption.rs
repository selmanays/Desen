#![allow(clippy::panic)]

//! Real App storage/publication and the normal pull verifier, with an
//! in-process transport serving the actual Registry's distribution payload.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use desen_app_server::{
    App, Config, decode_files, encode_files,
    http::{Reply, Request},
};
use desen_core::base::json::{self, Json};
use desen_store::Files;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const PASSWORD: &str = "fixture password with spaces";
const ORIGIN: &str = "https://app.example.test";

struct Fixture {
    path: PathBuf,
    app: App,
}
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "desen-source-image-adoption-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).unwrap();
        let app = App::open(&path, Config::new(ORIGIN))
            .unwrap()
            .with_registry(
                desen_registry::Registry::open(path.join("registry")).unwrap(),
                "https://registry.example.test/",
            )
            .unwrap();
        App::create_account(&path, "ada@example.test", "Ada", PASSWORD).unwrap();
        Self { path, app }
    }
    fn create_files(&self, cookie: &str, files: &Files) -> Json {
        let reply = self.app.handle(&request(
            "POST",
            "/app/v1/projects",
            Some(cookie),
            obj(vec![("name", txt("Image source")), ("files", encode_files(files))]),
        ));
        assert_eq!(reply.status, 201, "{}", String::from_utf8_lossy(&reply.body));
        value(&reply)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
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
fn value(reply: &Reply) -> Json {
    json::parse_bytes(&reply.body).unwrap()
}
fn text<'a>(value: &'a Json, field: &str) -> &'a str {
    match value.get(field).unwrap() {
        Json::String(value) => value,
        _ => panic!("Expected text"),
    }
}
fn publication_files(identity: &str) -> Files {
    let given = vec![
        (
            "package.dsn".into(),
            format!("desen 1\n\npackage {identity}\n  version: \"0.0.0\"\n  engine: \"1.0\"\n").into_bytes(),
        ),
        (
            "templates/card.dsn".into(),
            b"thing card\n  geometry.size: 100\n  structure.template: true\n".to_vec(),
        ),
    ];
    let (package, diagnostics) = desen_core::syntax::parse_package(&given);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    desen_core::syntax::format_package(&package.unwrap())
        .into_iter()
        .map(|(path, text)| (path, text.into_bytes()))
        .collect()
}
use desen_cli::distribution;
use desen_core::authoring::Session;
use desen_core::base::base64;

fn obj(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(key, value)| (key.into(), value)).collect())
}
fn txt(value: &str) -> Json {
    Json::String(value.into())
}
fn api(session: &mut Session, method: &str, fields: Vec<(&str, Json)>) -> Json {
    let mut envelope = vec![("api", Json::Number(1.0)), ("id", txt("image-source")), ("method", txt(method))];
    envelope.extend(fields);
    let response = session.handle(&obj(envelope));
    assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{}", response.to_text());
    response.get("result").unwrap().clone()
}
fn login_again(app: &App) -> String {
    let reply = app.handle(&request(
        "POST",
        "/app/v1/login",
        None,
        obj(vec![("email", txt("ada@example.test")), ("password", txt(PASSWORD))]),
    ));
    assert_eq!(reply.status, 200);
    reply.headers.iter().find(|(key, _)| key == "Set-Cookie").unwrap().1.split(';').next().unwrap().into()
}
fn read_tree(root: &std::path::Path) -> Files {
    let mut files = Files::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        for entry in fs::read_dir(root.join(&relative)).unwrap() {
            let entry = entry.unwrap();
            let path = relative.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                pending.push(path);
            } else {
                files.insert(path.to_str().unwrap().replace('\\', "/"), fs::read(entry.path()).unwrap());
            }
        }
    }
    files
}
struct SavedRegistry {
    registry: desen_registry::Registry,
    identity: String,
    requests: usize,
}
impl distribution::Transport for SavedRegistry {
    fn send(&mut self, request: &distribution::Request) -> Result<distribution::Response, String> {
        assert_eq!(request.url, format!("https://registry.example.test/v1/packages/{}", self.identity));
        assert!(request.body.is_none());
        assert!(request.token.is_none());
        self.requests += 1;
        let publication = self.registry.get(&self.identity, None).map_err(|error| error.to_string())?;
        Ok(distribution::Response {
            status: 200,
            body: desen_registry::http::distribution(&publication).to_text().into_bytes(),
        })
    }
}

#[test]
fn actual_image_import_guarded_save_reopen_publish_and_cli_pull_keep_original_source_bytes() {
    for (selected, mime, bytes, extension) in [
        ("selected.png", "image/png", &include_bytes!("../fixtures/source-image.png")[..], "png"),
        ("selected.jpg", "image/jpeg", &include_bytes!("../fixtures/source-image.jpg")[..], "jpg"),
    ] {
        let fixture = Fixture::new();
        let cookie = login_again(&fixture.app);
        let source = publication_files("ada/image-source");
        let project = fixture.create_files(&cookie, &source);
        let id = text(&project, "id");
        let target = format!("/app/v1/projects/{id}");
        let mut session = Session::new();
        api(
            &mut session,
            "open",
            vec![(
                "files",
                Json::Object(
                    source
                        .iter()
                        .map(|(path, bytes)| (path.clone(), txt(std::str::from_utf8(bytes).unwrap())))
                        .collect(),
                ),
            )],
        );
        let revision = session.revision().unwrap();
        api(
            &mut session,
            "apply",
            vec![
                ("expected_revision", txt(&revision)),
                (
                    "commands",
                    Json::Array(vec![
                        obj(vec![
                            ("op", txt("add-asset")),
                            ("folder", txt("images")),
                            ("name", txt("portrait")),
                            (
                                "file",
                                obj(vec![
                                    ("name", txt(selected)),
                                    ("mime", txt(mime)),
                                    ("base64", txt(&base64::encode(bytes))),
                                ]),
                            ),
                        ]),
                        obj(vec![
                            ("op", txt("set")),
                            ("target", txt("templates/card.dsn#card@content.image.source")),
                            ("value", obj(vec![("$desen", txt("portrait"))])),
                        ]),
                    ]),
                ),
            ],
        );
        let changes = session.change_set_files().unwrap();
        assert_eq!(changes.pending, 0, "The actual file command must close its verified checkpoint.");
        let asset = format!("assets/images/portrait.{extension}");
        assert_eq!(changes.files[&asset], bytes);
        assert!(
            String::from_utf8_lossy(&changes.files["templates/card.dsn"]).contains("content.image: portrait")
        );
        let save_request = request(
            "PUT",
            &target,
            Some(&cookie),
            obj(vec![
                ("revision", project.get("revision").unwrap().clone()),
                ("files", encode_files(&changes.files)),
            ]),
        );
        let saved = fixture.app.handle(&save_request);
        assert_eq!(saved.status, 200, "{}", String::from_utf8_lossy(&saved.body));
        assert_eq!(
            fixture.app.handle(&save_request).status,
            409,
            "A stale Save must not make another durable revision."
        );
        let saved_revision = value(&saved).get("revision").unwrap().clone();
        let reopened = App::open(&fixture.path, Config::new(ORIGIN)).unwrap();
        let reopened_cookie = login_again(&reopened);
        let fresh = reopened.handle(&request("GET", &target, Some(&reopened_cookie), Json::Null));
        assert_eq!(fresh.status, 200);
        let fresh = value(&fresh);
        assert_eq!(fresh.get("revision"), Some(&saved_revision));
        assert_eq!(decode_files(fresh.get("files").unwrap()).unwrap(), changes.files);
        let Json::Number(sequence) = changes.record.get("sequence").unwrap() else { panic!("sequence") };
        session.acknowledge(*sequence as usize).unwrap();
        let published = fixture.app.handle(&request(
            "POST",
            &format!("{target}/publish"),
            Some(&cookie),
            obj(vec![("revision", saved_revision)]),
        ));
        assert_eq!(published.status, 201, "{}", String::from_utf8_lossy(&published.body));
        let publication = value(&published);
        let published_files = decode_files(publication.get("files").unwrap()).unwrap();
        assert_eq!(published_files[&asset], bytes);
        assert!(!published_files.keys().any(|path| path.starts_with("history/")));
        let consumer = fixture.path.join("consumer");
        fs::create_dir(&consumer).unwrap();
        let mut transport = SavedRegistry {
            registry: desen_registry::Registry::open(fixture.path.join("registry")).unwrap(),
            identity: text(&publication, "identity").into(),
            requests: 0,
        };
        let options = distribution::Options {
            identity: Some(transport.identity.clone()),
            registry: Some("https://registry.example.test/".into()),
            ..distribution::Options::default()
        };
        distribution::run_with_transport("pull", &options, &consumer, None, &mut transport).unwrap();
        assert_eq!(transport.requests, 1);
        let pulled = read_tree(&consumer.join("desen.package"));
        assert_eq!(pulled, published_files);
        assert_eq!(pulled[&asset], bytes);
        assert!(consumer.join("bindings.json").is_file());
        assert!(!consumer.join("history").exists());
    }
}
