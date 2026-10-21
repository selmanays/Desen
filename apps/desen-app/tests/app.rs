#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use desen_app_server::{
    App, Config, CookieSecurity, decode_files, encode_files,
    http::{Reply, Request},
};
use desen_core::base::json::{self, Json};
use desen_store::{Files, Store};

static NEXT: AtomicU64 = AtomicU64::new(1);
const PASSWORD: &str = "fixture password with spaces";
const ORIGIN: &str = "https://app.example.test";

struct Fixture {
    path: PathBuf,
    app: App,
}

impl Fixture {
    fn new() -> Self {
        Self::configured(false)
    }

    fn configured(publication: bool) -> Self {
        Self::configured_with_url(publication.then_some("https://registry.example.test/"))
    }

    fn configured_with_url(registry_url: Option<&str>) -> Self {
        let path = std::env::temp_dir().join(format!(
            "desen-app-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let app = App::open(&path, Config::new(ORIGIN)).unwrap();
        let app = if let Some(url) = registry_url {
            app.with_registry(desen_registry::Registry::open(path.join("registry")).unwrap(), url).unwrap()
        } else {
            app
        };
        App::create_account(&path, "ada@example.test", "Ada", PASSWORD).unwrap();
        App::create_account(&path, "lin@example.test", "Lin", PASSWORD).unwrap();
        Self { path, app }
    }

    fn login(&self, email: &str, previous: Option<&str>) -> (Json, String) {
        let reply = self.app.handle(&request(
            "POST",
            "/app/v1/login",
            previous,
            Json::Object(vec![
                ("email".into(), Json::String(email.into())),
                ("password".into(), Json::String(PASSWORD.into())),
            ]),
        ));
        assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
        let cookie = reply
            .headers
            .iter()
            .find(|(name, _)| name == "Set-Cookie")
            .unwrap()
            .1
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        (value(&reply), cookie)
    }

    fn create(&self, cookie: &str) -> Json {
        self.create_files(cookie, &files("first"))
    }

    fn create_files(&self, cookie: &str, files: &Files) -> Json {
        let reply = self.app.handle(&request(
            "POST",
            "/app/v1/projects",
            Some(cookie),
            Json::Object(vec![
                ("name".into(), Json::String("Design".into())),
                ("files".into(), encode_files(files)),
            ]),
        ));
        assert_eq!(reply.status, 201);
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
fn text<'a>(value: &'a Json, name: &str) -> &'a str {
    match value.get(name).unwrap() {
        Json::String(value) => value,
        _ => unreachable!(),
    }
}
fn files(content: &str) -> Files {
    BTreeMap::from([
        ("package.dsn".into(), b"desen 1\npackage ada/design\n".to_vec()),
        ("pages/home.dsn".into(), content.as_bytes().to_vec()),
    ])
}

fn publication_files(identity: &str) -> Files {
    let files = BTreeMap::from([
        (
            "package.dsn".into(),
            format!("desen 1\n\npackage {identity}\n  version: \"0.0.0\"\n  engine: \"1.0\"\n").into_bytes(),
        ),
        (
            "templates/card.dsn".into(),
            b"thing card\n  geometry.size: 100\n  structure.template: true\n".to_vec(),
        ),
    ]);
    let pairs = files.into_iter().collect::<Vec<_>>();
    let (package, diagnostics) = desen_core::syntax::parse_package(&pairs);
    assert!(
        !diagnostics.iter().any(|diagnostic| diagnostic.severity == desen_core::diag::Severity::Error),
        "{diagnostics:?}"
    );
    desen_core::syntax::format_package(&package.unwrap())
        .into_iter()
        .map(|(path, text)| (path, text.into_bytes()))
        .collect()
}

#[test]
fn source_maps_accept_formatted_text_and_binary_files_with_the_same_path_and_byte_limits() {
    let expected = Files::from([
        ("package.dsn".into(), "desen 1\npackage ada/çizim\n".as_bytes().to_vec()),
        ("assets/pixel.bin".into(), vec![0, 255, 0]),
    ]);
    let Json::Object(mut mixed) = encode_files(&expected) else { unreachable!() };
    mixed.iter_mut().find(|(path, _)| path == "package.dsn").unwrap().1 =
        Json::String(String::from_utf8(expected["package.dsn"].clone()).unwrap());
    assert_eq!(decode_files(&Json::Object(mixed)).unwrap(), expected);
    for (path, value, status) in [
        ("../outside", Json::String("source".into()), 400),
        ("package.dsn", Json::Number(1.0), 400),
        ("package.dsn", Json::String("a".repeat(16 * 1024 * 1024)), 413),
    ] {
        assert_eq!(decode_files(&Json::Object(vec![(path.into(), value)])).unwrap_err().status, status);
    }
    assert_eq!(
        decode_files(&Json::Object(vec![
            ("package.dsn".into(), Json::String("one".into())),
            ("package.dsn".into(), Json::String("two".into())),
        ]))
        .unwrap_err()
        .status,
        400
    );
    let fixture = Fixture::new();
    let (_, cookie) = fixture.login("ada@example.test", None);
    let created = fixture.app.handle(&request(
        "POST",
        "/app/v1/projects",
        Some(&cookie),
        Json::Object(vec![
            ("name".into(), Json::String("Formatted package".into())),
            ("files".into(), Json::Object(vec![("package.dsn".into(), Json::String("first".into()))])),
        ]),
    ));
    assert_eq!(created.status, 201);
    let project = value(&created);
    let saved = fixture.app.handle(&request(
        "PUT",
        &format!("/app/v1/projects/{}", text(&project, "id")),
        Some(&cookie),
        Json::Object(vec![
            ("revision".into(), project.get("revision").unwrap().clone()),
            ("files".into(), Json::Object(vec![("package.dsn".into(), Json::String("second".into()))])),
        ]),
    ));
    assert_eq!(saved.status, 200);
    assert_eq!(
        value(&saved).get("files"),
        Some(&encode_files(&Files::from([("package.dsn".into(), b"second".to_vec())])))
    );
}

#[test]
fn typed_package_files_envelope_combines_source_and_assets_without_losing_or_repeating_paths() {
    let expected = Files::from([
        ("package.dsn".into(), b"desen 1\npackage ada/design\n".to_vec()),
        ("assets/pixel.bin".into(), vec![0, 255, 0]),
    ]);
    let binary = encode_files(&expected).get("assets/pixel.bin").unwrap().clone();
    let envelope = |source, assets| Json::Object(vec![("source".into(), source), ("assets".into(), assets)]);
    let source = Json::Object(vec![
        ("package.dsn".into(), Json::String(String::from_utf8(expected["package.dsn"].clone()).unwrap())),
        ("assets/pixel.bin".into(), Json::Null),
    ]);
    let assets =
        Json::Object(vec![("package.dsn".into(), Json::Null), ("assets/pixel.bin".into(), binary.clone())]);
    assert_eq!(decode_files(&envelope(source.clone(), assets.clone())).unwrap(), expected);
    let repeated = Json::Object(vec![("package.dsn".into(), binary.clone())]);
    assert_eq!(decode_files(&envelope(source.clone(), repeated)).unwrap_err().status, 400);
    assert_eq!(
        decode_files(&envelope(
            source.clone(),
            Json::Object(vec![("wrong".into(), Json::String("text".into()))])
        ))
        .unwrap_err()
        .status,
        400
    );
    assert_eq!(
        decode_files(&envelope(Json::Object(vec![("wrong".into(), binary)]), assets.clone()))
            .unwrap_err()
            .status,
        400
    );
    let fixture = Fixture::new();
    let (_, cookie) = fixture.login("ada@example.test", None);
    let created = fixture.app.handle(&request(
        "POST",
        "/app/v1/projects",
        Some(&cookie),
        Json::Object(vec![
            ("name".into(), Json::String("Typed package".into())),
            ("files".into(), envelope(source, assets)),
        ]),
    ));
    assert_eq!(created.status, 201);
    let project = value(&created);
    let opened = fixture.app.handle(&request(
        "GET",
        &format!("/app/v1/projects/{}", text(&project, "id")),
        Some(&cookie),
        Json::Null,
    ));
    assert_eq!(value(&opened).get("files"), Some(&encode_files(&expected)));
}

#[test]
fn project_list_limits_the_response_without_blocking_new_project_storage() {
    let fixture = Fixture::new();
    let (account, cookie) = fixture.login("ada@example.test", None);
    fixture.create(&cookie);
    let metadata = fixture.path.join("accounts").join(text(&account, "id")).join("metadata");
    for index in 0..1024 {
        fs::write(metadata.join(format!("{index:032x}.json")), b"{}").unwrap();
    }
    let list = fixture.app.handle(&request("GET", "/app/v1/projects", Some(&cookie), Json::Null));
    assert_eq!(list.status, 413);
    let created = fixture.create(&cookie);
    let opened = fixture.app.handle(&request(
        "GET",
        &format!("/app/v1/projects/{}", text(&created, "id")),
        Some(&cookie),
        Json::Null,
    ));
    assert_eq!(opened.status, 200);
}

#[test]
fn publication_uses_the_saved_revision_and_reserves_identity_for_its_account() {
    let fixture = Fixture::configured(true);
    let (_, ada) = fixture.login("ada@example.test", None);
    let (_, lin) = fixture.login("lin@example.test", None);
    let source = publication_files("ada/design");
    let project = fixture.create_files(&ada, &source);
    let id = text(&project, "id");
    let target = format!("/app/v1/projects/{id}/publish");
    let publication_body = Json::Object(vec![("revision".into(), project.get("revision").unwrap().clone())]);
    assert_eq!(fixture.app.handle(&request("POST", &target, None, publication_body.clone())).status, 401);
    assert_eq!(
        fixture.app.handle(&request("POST", &target, Some(&lin), publication_body.clone())).status,
        404
    );
    assert_eq!(
        fixture
            .app
            .handle(&request(
                "POST",
                &target,
                Some(&ada),
                Json::Object(vec![("revision".into(), Json::String("r0000000000000000".into()))])
            ))
            .status,
        404
    );
    let first = fixture.app.handle(&request("POST", &target, Some(&ada), publication_body.clone()));
    assert_eq!(first.status, 201, "{}", String::from_utf8_lossy(&first.body));
    let published = value(&first);
    assert_eq!(text(&published, "identity"), "ada/design");
    assert_eq!(text(&published, "version"), "0.1.0");
    assert_eq!(text(&published, "registry"), "https://registry.example.test/");
    assert!(published.get("files").is_some());
    assert!(published.get("token").is_none());
    let registry = desen_registry::Registry::open(fixture.path.join("registry")).unwrap();
    assert!(registry.contains("ada/design").unwrap());
    assert_eq!(registry.get("ada/design", None).unwrap().version, "0.1.0");
    let second = fixture.app.handle(&request("POST", &target, Some(&ada), publication_body));
    assert_eq!(second.status, 201);
    assert_eq!(text(&value(&second), "version"), "0.1.1");
    let own_project = fixture.create_files(&lin, &source);
    let takeover = fixture.app.handle(&request(
        "POST",
        &format!("/app/v1/projects/{}/publish", text(&own_project, "id")),
        Some(&lin),
        Json::Object(vec![("revision".into(), own_project.get("revision").unwrap().clone())]),
    ));
    assert_eq!(takeover.status, 409);
    assert_eq!(registry.get("ada/design", None).unwrap().version, "0.1.1");
    let saved = value(&fixture.app.handle(&request(
        "GET",
        &format!("/app/v1/projects/{id}"),
        Some(&ada),
        Json::Null,
    )));
    assert_eq!(saved.get("files").unwrap(), &encode_files(&source));
}

#[test]
fn publication_registry_urls_preserve_valid_base_paths_without_accepting_unsafe_urls() {
    for url in ["https://packages.example.test/team/", "http://127.0.0.1:8000/team/%20/"] {
        let fixture = Fixture::configured_with_url(Some(url));
        let (_, cookie) = fixture.login("ada@example.test", None);
        let project = fixture.create_files(&cookie, &publication_files("ada/path"));
        let response = fixture.app.handle(&request(
            "POST",
            &format!("/app/v1/projects/{}/publish", text(&project, "id")),
            Some(&cookie),
            Json::Object(vec![("revision".into(), project.get("revision").unwrap().clone())]),
        ));
        assert_eq!(response.status, 201);
        assert_eq!(text(&value(&response), "registry"), url);
    }
    for url in [
        "http://packages.example.test/",
        "https://user:secret@packages.example.test/",
        "https://packages.example.test/team/?token=secret",
        "https://packages.example.test/team/#fragment",
        "https://packages.example.test/team/%xx",
        "https://packages.example.test/team/\"$(command)",
    ] {
        let fixture = Fixture::new();
        assert!(
            App::open(&fixture.path, Config::new(ORIGIN))
                .unwrap()
                .with_registry(desen_registry::Registry::open(fixture.path.join("registry")).unwrap(), url)
                .is_err(),
            "{url}"
        );
    }
}

#[test]
fn existing_operator_publications_cannot_be_claimed_and_failed_input_claims_nothing() {
    let fixture = Fixture::configured(true);
    let (_, cookie) = fixture.login("ada@example.test", None);
    let source = publication_files("operator/design");
    let registry = desen_registry::Registry::open(fixture.path.join("registry")).unwrap();
    assert!(!registry.contains("operator/design").unwrap());
    registry.publish(&source).unwrap();
    let project = fixture.create_files(&cookie, &source);
    let target = format!("/app/v1/projects/{}/publish", text(&project, "id"));
    let reply = fixture.app.handle(&request(
        "POST",
        &target,
        Some(&cookie),
        Json::Object(vec![("revision".into(), project.get("revision").unwrap().clone())]),
    ));
    assert_eq!(reply.status, 409);
    assert_eq!(registry.get("operator/design", None).unwrap().version, "0.1.0");
    let bad = fixture.create(&cookie);
    let reply = fixture.app.handle(&request(
        "POST",
        &format!("/app/v1/projects/{}/publish", text(&bad, "id")),
        Some(&cookie),
        Json::Object(vec![("revision".into(), bad.get("revision").unwrap().clone())]),
    ));
    assert_eq!(reply.status, 422);
    assert_eq!(fs::read_dir(fixture.path.join("publication-owners")).unwrap().count(), 0);
}

#[test]
fn offline_operator_adoption_preserves_existing_identity_ownership() {
    let fixture = Fixture::configured(true);
    let (account, cookie) = fixture.login("ada@example.test", None);
    let source = publication_files("operator/bootstrap");
    let registry_path = fixture.path.join("registry");
    let registry = desen_registry::Registry::open(&registry_path).unwrap();
    registry.publish(&source).unwrap();
    let assign =
        |email, identity| App::assign_publication_owner(&fixture.path, &registry_path, email, identity);
    assert!(assign("missing@example.test", "operator/bootstrap").is_err());
    assert!(assign("ada@example.test", "operator/missing").is_err());
    assert!(assign("ada@example.test", "../bootstrap").is_err());
    assert_eq!(fs::read_dir(fixture.path.join("publication-owners")).unwrap().count(), 0);
    let result = assign("ADA@example.test", "operator/bootstrap").unwrap();
    assert_eq!(result.get("account"), account.get("id"));
    assert_eq!(assign("ada@example.test", "operator/bootstrap").unwrap(), result);
    assert!(assign("lin@example.test", "operator/bootstrap").is_err());
    assert_eq!(registry.get("operator/bootstrap", None).unwrap().version, "0.1.0");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_desen-app-server"))
        .args([
            "assign-publication-owner",
            "--root",
            fixture.path.to_str().unwrap(),
            "--registry-root",
            registry_path.to_str().unwrap(),
            "--email",
            "ada@example.test",
            "--identity",
            "operator/bootstrap",
        ])
        .output()
        .unwrap();
    assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
    assert_eq!(json::parse_bytes(&status.stdout).unwrap(), result);
    let project = fixture.create_files(&cookie, &source);
    let response = fixture.app.handle(&request(
        "POST",
        &format!("/app/v1/projects/{}/publish", text(&project, "id")),
        Some(&cookie),
        Json::Object(vec![("revision".into(), project.get("revision").unwrap().clone())]),
    ));
    assert_eq!(response.status, 201);
    assert_eq!(text(&value(&response), "version"), "0.1.1");
    let (_, other) = fixture.login("lin@example.test", None);
    let other_project = fixture.create_files(&other, &source);
    assert_eq!(
        fixture
            .app
            .handle(&request(
                "POST",
                &format!("/app/v1/projects/{}/publish", text(&other_project, "id")),
                Some(&other),
                Json::Object(vec![("revision".into(), other_project.get("revision").unwrap().clone())])
            ))
            .status,
        409
    );
}

#[test]
fn publication_of_an_earlier_durable_revision_keeps_the_newer_saved_project_intact() {
    let fixture = Fixture::configured(true);
    let (_, cookie) = fixture.login("ada@example.test", None);
    let source = publication_files("ada/historical");
    let project = fixture.create_files(&cookie, &source);
    let id = text(&project, "id");
    let target = format!("/app/v1/projects/{id}");
    let mut newer = source.clone();
    let changed = String::from_utf8(newer["templates/card.dsn"].clone()).unwrap().replace("100", "110");
    newer.insert("templates/card.dsn".into(), changed.into_bytes());
    let saved = fixture.app.handle(&request(
        "PUT",
        &target,
        Some(&cookie),
        Json::Object(vec![
            ("revision".into(), project.get("revision").unwrap().clone()),
            ("files".into(), encode_files(&newer)),
        ]),
    ));
    assert_eq!(saved.status, 200);
    let published = fixture.app.handle(&request(
        "POST",
        &format!("{target}/publish"),
        Some(&cookie),
        Json::Object(vec![("revision".into(), project.get("revision").unwrap().clone())]),
    ));
    assert_eq!(published.status, 201);
    let published = value(&published);
    let published_files = decode_files(published.get("files").unwrap()).unwrap();
    assert_eq!(published_files["templates/card.dsn"], source["templates/card.dsn"]);
    let opened = fixture.app.handle(&request("GET", &target, Some(&cookie), Json::Null));
    assert_eq!(value(&opened).get("files"), Some(&encode_files(&newer)));
    assert_eq!(value(&opened).get("revision"), value(&saved).get("revision"));
}

#[test]
fn unreadable_snapshot_is_rejected_before_a_revision_is_created() {
    let fixture = Fixture::new();
    let (_, cookie) = fixture.login("ada@example.test", None);
    let project = fixture.create(&cookie);
    let target = format!("/app/v1/projects/{}", text(&project, "id"));
    let large = Files::from([("large.bin".into(), vec![0; 12 * 1024 * 1024])]);
    let reply = fixture.app.handle(&request(
        "PUT",
        &target,
        Some(&cookie),
        Json::Object(vec![
            ("revision".into(), project.get("revision").unwrap().clone()),
            ("files".into(), encode_files(&large)),
        ]),
    ));
    assert_eq!(reply.status, 413);
    let current = value(&fixture.app.handle(&request("GET", &target, Some(&cookie), Json::Null)));
    assert_eq!(current.get("revision"), project.get("revision"));
    assert_eq!(current.get("files"), Some(&encode_files(&files("first"))));
}

#[test]
fn every_project_route_authorizes_the_account_and_source_is_private() {
    let fixture = Fixture::new();
    let (ada, cookie) = fixture.login("ada@example.test", None);
    let (_, other) = fixture.login("lin@example.test", None);
    let project = fixture.create(&cookie);
    let id = text(&project, "id");
    let revision = text(&project, "revision");
    assert_eq!(
        value(&fixture.app.handle(&request("GET", "/app/v1/projects", Some(&other), Json::Null))),
        Json::Array(vec![])
    );
    for (method, path, body) in [
        ("GET", format!("/app/v1/projects/{id}"), Json::Null),
        ("GET", format!("/app/v1/projects/{id}/history"), Json::Null),
        ("GET", format!("/app/v1/projects/{id}/revisions/{revision}"), Json::Null),
        ("GET", format!("/app/v1/projects/{id}/export"), Json::Null),
        ("GET", format!("/app/v1/projects/{id}/export-link"), Json::Null),
        ("GET", format!("/app/v1/projects/{id}/export.zip"), Json::Null),
        ("GET", format!("/app/v1/projects/{id}/export-file"), Json::Null),
        (
            "PUT",
            format!("/app/v1/projects/{id}"),
            Json::Object(vec![
                ("revision".into(), Json::String(revision.into())),
                ("files".into(), encode_files(&files("stolen"))),
            ]),
        ),
    ] {
        assert_eq!(fixture.app.handle(&request(method, &path, Some(&other), body.clone())).status, 404);
        assert_eq!(fixture.app.handle(&request(method, &path, None, body)).status, 401);
    }
    let location = fixture.path.join("accounts").join(text(&ada, "id")).join("projects").join(id);
    assert!(location.join("desen.package/package.dsn").is_file());
    assert!(location.join("history/index.json").is_file());
    assert_eq!(Store::open(location).unwrap().read(None).unwrap(), files("first"));
    let publish = format!("/app/v1/projects/{id}/publish");
    assert_eq!(
        fixture.app.source(&request("POST", &publish, Some(&cookie), Json::Null), id).unwrap(),
        files("first")
    );
    assert_eq!(
        fixture.app.source(&request("POST", &publish, Some(&other), Json::Null), id).unwrap_err().status,
        404
    );
}

#[test]
fn authenticated_zip_download_preserves_the_complete_project_and_revokes_access_on_logout() {
    let fixture = Fixture::new();
    let (account, cookie) = fixture.login("ada@example.test", None);
    let created = fixture.app.handle(&request(
        "POST",
        "/app/v1/projects",
        Some(&cookie),
        Json::Object(vec![
            ("name".into(), Json::String("scope/design".into())),
            ("files".into(), encode_files(&files("first"))),
        ]),
    ));
    assert_eq!(created.status, 201);
    let project = value(&created);
    let id = text(&project, "id");
    let target = format!("/app/v1/projects/{id}");
    let saved = fixture.app.handle(&request(
        "PUT",
        &target,
        Some(&cookie),
        Json::Object(vec![
            ("revision".into(), Json::String(text(&project, "revision").into())),
            ("files".into(), encode_files(&files("second"))),
        ]),
    ));
    assert_eq!(saved.status, 200);
    let mut download_request = request("GET", &format!("{target}/export.zip"), Some(&cookie), Json::Null);
    // A same-origin <a download> navigation does not carry an Origin header.
    download_request.headers.remove("origin");
    download_request.headers.insert("sec-fetch-site".into(), "same-origin".into());
    let link = value(&fixture.app.handle(&request(
        "GET",
        &format!("{target}/export-link"),
        Some(&cookie),
        Json::Null,
    )));
    assert_eq!(text(&link, "name"), "scope-design.zip");
    assert!(text(&link, "url").starts_with(&format!("{ORIGIN}/app/v1/downloads/")));
    let zip = fixture.app.handle(&download_request);
    assert_eq!(zip.status, 200);
    assert!(zip.headers.iter().any(|(name, value)| name == "Content-Type" && value == "application/zip"));
    let disposition = &zip.headers.iter().find(|(name, _)| name == "Content-Disposition").unwrap().1;
    assert!(disposition.starts_with("attachment; filename=\""));
    assert_eq!(disposition, "attachment; filename=\"scope-design.zip\"; filename*=UTF-8''scope-design.zip");
    let location = fixture.path.join("accounts").join(text(&account, "id")).join("projects").join(id);
    let expected = Store::open(location).unwrap().export().unwrap();
    assert_eq!(zip_entries(&zip.body), expected);
    let downloadable =
        fixture.app.handle(&request("GET", &format!("{target}/export-file"), Some(&cookie), Json::Null));
    assert_eq!(downloadable.status, 200);
    let downloadable = value(&downloadable);
    assert_eq!(text(&downloadable, "name"), "scope-design.zip");
    let content = downloadable.get("content").unwrap();
    assert_eq!(text(content, "type"), "application/zip");
    assert_eq!(text(content, "name"), text(&downloadable, "name"));
    assert_eq!(desen_core::base::base64::decode(text(content, "data")).unwrap(), zip.body);
    for (name, filename, encoded) in [
        ("Çizim \"one\"".into(), Some("Çizim -one-.zip".into()), Some("%C3%87izim%20-one-.zip".into())),
        (".. /\\:*?<>| ..".into(), Some("--------.zip".into()), Some("--------.zip".into())),
        ("cOn.draft".into(), Some("_cOn.draft.zip".into()), Some("_cOn.draft.zip".into())),
        (format!("CON{}X", " ".repeat(248)), Some("_CON.zip".into()), Some("_CON.zip".into())),
        (
            format!("NUL.{}", "a".repeat(247)),
            Some(format!("_NUL.{}.zip", "a".repeat(246))),
            Some(format!("_NUL.{}.zip", "a".repeat(246))),
        ),
        ("LPT¹".into(), Some("_LPT¹.zip".into()), Some("_LPT%C2%B9.zip".into())),
        ("...".into(), None, None),
        ("a".repeat(256), Some(format!("{}.zip", "a".repeat(251))), Some(format!("{}.zip", "a".repeat(251)))),
        (
            "é".repeat(128),
            Some(format!("{}.zip", "é".repeat(125))),
            Some(format!("{}.zip", "%C3%A9".repeat(125))),
        ),
    ] {
        let created = fixture.app.handle(&request(
            "POST",
            "/app/v1/projects",
            Some(&cookie),
            Json::Object(vec![
                ("name".into(), Json::String(name)),
                ("files".into(), encode_files(&files("portable"))),
            ]),
        ));
        assert_eq!(created.status, 201);
        let project = value(&created);
        let id = text(&project, "id");
        let target = format!("/app/v1/projects/{id}");
        let filename = filename.unwrap_or_else(|| format!("{id}.zip"));
        let encoded = encoded.unwrap_or_else(|| filename.clone());
        let link =
            fixture.app.handle(&request("GET", &format!("{target}/export-link"), Some(&cookie), Json::Null));
        assert_eq!(link.status, 200);
        assert_eq!(text(&value(&link), "name"), filename);
        let downloadable =
            fixture.app.handle(&request("GET", &format!("{target}/export-file"), Some(&cookie), Json::Null));
        assert_eq!(downloadable.status, 200);
        let downloadable = value(&downloadable);
        assert_eq!(text(&downloadable, "name"), filename);
        let content = downloadable.get("content").unwrap();
        assert_eq!(text(content, "name"), filename);
        let zip =
            fixture.app.handle(&request("GET", &format!("{target}/export.zip"), Some(&cookie), Json::Null));
        assert_eq!(zip.status, 200);
        assert!(filename.len() <= 255);
        let disposition = &zip.headers.iter().find(|(name, _)| name == "Content-Disposition").unwrap().1;
        assert!(disposition.is_ascii());
        assert!(disposition.ends_with(&format!("filename*=UTF-8''{encoded}")));
        assert_eq!(desen_core::base::base64::decode(text(content, "data")).unwrap(), zip.body);
    }
    assert_eq!(fixture.app.handle(&request("POST", "/app/v1/logout", Some(&cookie), Json::Null)).status, 204);
    assert_eq!(fixture.app.handle(&download_request).status, 401);
}

#[test]
fn downloadable_file_rejects_the_combined_encoded_and_decoded_budget_without_pruning_history() {
    let fixture = Fixture::new();
    let (_, cookie) = fixture.login("ada@example.test", None);
    let mut bytes = vec![0; 4 * 1024 * 1024];
    let mut random = 0x123456789abcdef0_u64;
    for byte in &mut bytes {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        *byte = random as u8;
    }
    let source = Files::from([("large.bin".into(), bytes)]);
    let project = fixture.create_files(&cookie, &source);
    let target = format!("/app/v1/projects/{}", text(&project, "id"));
    let before =
        value(&fixture.app.handle(&request("GET", &format!("{target}/history"), Some(&cookie), Json::Null)));
    let limited =
        fixture.app.handle(&request("GET", &format!("{target}/export-file"), Some(&cookie), Json::Null));
    assert_eq!(limited.status, 413);
    let direct =
        fixture.app.handle(&request("GET", &format!("{target}/export.zip"), Some(&cookie), Json::Null));
    assert_eq!(direct.status, 200);
    assert!(zip_entries(&direct.body).contains_key("desen.package/large.bin"));
    let after =
        value(&fixture.app.handle(&request("GET", &format!("{target}/history"), Some(&cookie), Json::Null)));
    assert_eq!(before, after);
}

fn zip_entries(zip: &[u8]) -> Files {
    let mut child = Command::new("python3")
        .args([
            "-c",
            r#"
import io,sys,zipfile
archive=zipfile.ZipFile(io.BytesIO(sys.stdin.buffer.read()))
assert archive.testzip() is None
assert len(archive.namelist())==len(set(archive.namelist()))
for name in archive.namelist():
    path=name.encode('utf-8');content=archive.read(name)
    sys.stdout.buffer.write(len(path).to_bytes(4,'little'))
    sys.stdout.buffer.write(len(content).to_bytes(8,'little'))
    sys.stdout.buffer.write(path);sys.stdout.buffer.write(content)
"#,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(zip).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let mut entries = Files::new();
    let mut offset = 0;
    while offset < output.stdout.len() {
        let name_len = u32::from_le_bytes(output.stdout[offset..offset + 4].try_into().unwrap()) as usize;
        let content_len =
            u64::from_le_bytes(output.stdout[offset + 4..offset + 12].try_into().unwrap()) as usize;
        offset += 12;
        let name = String::from_utf8(output.stdout[offset..offset + name_len].to_vec()).unwrap();
        offset += name_len;
        assert!(entries.insert(name, output.stdout[offset..offset + content_len].to_vec()).is_none());
        offset += content_len;
    }
    entries
}

#[test]
fn compressed_download_preserves_a_history_larger_than_the_response_budget() {
    let fixture = Fixture::new();
    let (account, cookie) = fixture.login("ada@example.test", None);
    let project = fixture.create(&cookie);
    let id = text(&project, "id");
    let location = fixture.path.join("accounts").join(text(&account, "id")).join("projects").join(id);
    let mut store = Store::open(location).unwrap();
    for version in 0..4 {
        let mut content = vec![b'a'; 5 * 1024 * 1024];
        content[0] = version;
        let source = Files::from([("large.bin".into(), content)]);
        let expected = store.receipt().id.clone();
        store.write(&expected, &source, Some("Preserved point"), 123 + u64::from(version)).unwrap();
    }
    assert!(matches!(store.export_limited(16 * 1024 * 1024, 16_384), Err(desen_store::Error::Limit)));
    let target = format!("/app/v1/projects/{id}");
    let before = store.history().unwrap();
    let direct =
        fixture.app.handle(&request("GET", &format!("{target}/export.zip"), Some(&cookie), Json::Null));
    assert_eq!(direct.status, 200);
    assert_eq!(zip_entries(&direct.body), store.export().unwrap());
    let downloadable =
        fixture.app.handle(&request("GET", &format!("{target}/export-file"), Some(&cookie), Json::Null));
    assert_eq!(downloadable.status, 200);
    let downloadable = value(&downloadable);
    let bytes = desen_core::base::base64::decode(text(downloadable.get("content").unwrap(), "data")).unwrap();
    assert_eq!(bytes, direct.body);
    assert_eq!(store.history().unwrap(), before);
}

#[test]
fn save_conflicts_and_durable_history_come_from_the_store() {
    let fixture = Fixture::new();
    let (_, cookie) = fixture.login("ada@example.test", None);
    let project = fixture.create(&cookie);
    let id = text(&project, "id");
    let initial = text(&project, "revision");
    let target = format!("/app/v1/projects/{id}");
    let save = request(
        "PUT",
        &target,
        Some(&cookie),
        Json::Object(vec![
            ("revision".into(), Json::String(initial.into())),
            ("files".into(), encode_files(&files("second"))),
            ("label".into(), Json::String("Milestone".into())),
        ]),
    );
    let saved = fixture.app.handle(&save);
    assert_eq!(saved.status, 200);
    assert_ne!(text(&value(&saved), "revision"), initial);
    assert_eq!(fixture.app.handle(&save).status, 409);
    let history =
        value(&fixture.app.handle(&request("GET", &format!("{target}/history"), Some(&cookie), Json::Null)));
    let Json::Array(history) = history else { unreachable!() };
    assert_eq!(history.len(), 2);
    assert_eq!(text(&history[0], "label"), "Milestone");
    let old = value(&fixture.app.handle(&request(
        "GET",
        &format!("{target}/revisions/{initial}"),
        Some(&cookie),
        Json::Null,
    )));
    assert_eq!(old.get("files").unwrap(), &encode_files(&files("first")));
    let exported =
        value(&fixture.app.handle(&request("GET", &format!("{target}/export"), Some(&cookie), Json::Null)));
    let Json::Object(exported) = exported else { unreachable!() };
    assert!(exported.iter().any(|(path, _)| path == "desen.package/package.dsn"));
    assert!(exported.iter().any(|(path, _)| path == "history/index.json"));
    assert!(
        exported.iter().all(|(path, _)| path.starts_with("desen.package/") || path.starts_with("history/"))
    );
    assert!(!exported.iter().any(|(_, file)| file.to_text().contains("password_hash")));
    let reopened = App::open(&fixture.path, Config::new(ORIGIN)).unwrap();
    assert_eq!(
        value(&reopened.handle(&request("GET", "/app/v1/current-user", Some(&cookie), Json::Null))),
        Json::Null
    );
}

#[test]
fn sessions_rotate_expire_and_logout_revokes_the_old_cookie() {
    let fixture = Fixture::new();
    let (_, first) = fixture.login("ada@example.test", None);
    let (_, second) = fixture.login("ada@example.test", Some(&first));
    assert_ne!(first, second);
    assert_eq!(
        value(&fixture.app.handle(&request("GET", "/app/v1/current-user", Some(&first), Json::Null))),
        Json::Null
    );
    let login = fixture.app.handle(&request(
        "POST",
        "/app/v1/login",
        None,
        Json::Object(vec![
            ("email".into(), Json::String("lin@example.test".into())),
            ("password".into(), Json::String(PASSWORD.into())),
        ]),
    ));
    let cookie = &login.headers[0].1;
    assert!(cookie.starts_with("__Host-desen_session="));
    for attribute in ["Path=/", "HttpOnly", "Secure", "SameSite=Strict"] {
        assert!(cookie.contains(attribute));
    }
    assert!(!cookie.contains("Domain="));
    let logout = fixture.app.handle(&request("POST", "/app/v1/logout", Some(&second), Json::Null));
    assert_eq!(logout.status, 204);
    assert!(logout.headers[0].1.contains("Max-Age=0"));
    assert_eq!(
        fixture.app.handle(&request("GET", "/app/v1/projects", Some(&second), Json::Null)).status,
        401
    );
    let Json::String(_) = value(&login).get("id").unwrap() else { unreachable!() };
    assert!(!String::from_utf8(login.body).unwrap().contains("session"));
    let future = u64::MAX - 1;
    let token = cookie.split(';').next().unwrap();
    assert_eq!(
        value(
            &fixture.app.handle_at(&request("GET", "/app/v1/current-user", Some(token), Json::Null), future)
        ),
        Json::Null
    );
}

#[test]
fn browser_origins_native_headers_json_duplicates_and_paths_are_checked() {
    let fixture = Fixture::new();
    let (_, cookie) = fixture.login("ada@example.test", None);
    for origin in ["https://attacker.example.test", "null", "https://app.example.test.attacker.test"] {
        let mut req = request("POST", "/app/v1/logout", Some(&cookie), Json::Null);
        req.headers.insert("origin".into(), origin.into());
        assert_eq!(fixture.app.handle(&req).status, 403);
    }
    let mut native = request("POST", "/app/v1/logout", Some(&cookie), Json::Null);
    native.headers.remove("origin");
    assert_eq!(fixture.app.handle(&native).status, 403);
    native.headers.insert("x-desen-client".into(), "native".into());
    native.headers.insert("sec-fetch-site".into(), "cross-site".into());
    assert_eq!(fixture.app.handle(&native).status, 403);
    native.headers.remove("sec-fetch-site");
    assert_eq!(fixture.app.handle(&native).status, 204);
    let (_, cookie) = fixture.login("ada@example.test", None);
    let mut repeated = request("POST", "/app/v1/projects", Some(&cookie), Json::Null);
    repeated.headers.insert("content-type".into(), "application/json".into());
    repeated.body = br#"{"name":"a","name":"b","files":{}}"#.to_vec();
    assert_eq!(fixture.app.handle(&repeated).status, 400);
    for path in [
        "/app/v1/projects/../secret",
        "/app/v1/projects/%2e%2e",
        "/app/v1/projects/foo?account=other",
        "/app/v1/projects/foo\\bar",
    ] {
        let status = fixture.app.handle(&request("GET", path, Some(&cookie), Json::Null)).status;
        assert!(matches!(status, 400 | 404));
    }
    let mut duplicate_cookie =
        request("GET", "/app/v1/current-user", Some(&format!("{cookie}; {cookie}")), Json::Null);
    assert_eq!(fixture.app.handle(&duplicate_cookie).status, 400);
    duplicate_cookie.headers.remove("host");
    assert_eq!(fixture.app.handle(&duplicate_cookie).status, 403);
}

#[test]
fn account_records_use_random_argon2_salts_and_concurrent_creation_is_exclusive() {
    let fixture = Fixture::new();
    let path = fixture.path.clone();
    let other = path.clone();
    let one = std::thread::spawn(move || App::create_account(path, "new@example.test", "New", PASSWORD));
    let two = std::thread::spawn(move || App::create_account(other, "NEW@example.test", "New", PASSWORD));
    let results = [one.join().unwrap(), two.join().unwrap()];
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert!(results.iter().any(|result| matches!(result, Err(desen_app_server::Error::Conflict))));
    let hashes = fs::read_dir(fixture.path.join("auth/accounts"))
        .unwrap()
        .map(|entry| {
            let value = json::parse_bytes(&fs::read(entry.unwrap().path()).unwrap()).unwrap();
            text(&value, "password_hash").to_owned()
        })
        .collect::<Vec<_>>();
    assert_eq!(hashes.len(), 3);
    assert!(hashes.iter().all(|hash| hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$")));
    assert!(hashes.iter().all(|hash| !hash.contains(PASSWORD)));
    assert_ne!(hashes[0], hashes[1]);
    let req = request(
        "POST",
        "/app/v1/login",
        None,
        Json::Object(vec![
            ("email".into(), Json::String("ada@example.test".into())),
            ("password".into(), Json::String("wrong".into())),
        ]),
    );
    let absent = request(
        "POST",
        "/app/v1/login",
        None,
        Json::Object(vec![
            ("email".into(), Json::String("absent@example.test".into())),
            ("password".into(), Json::String("wrong".into())),
        ]),
    );
    assert_eq!(fixture.app.handle(&req).body, fixture.app.handle(&absent).body);
    for _ in 0..9 {
        assert_eq!(fixture.app.handle(&req).status, 401);
    }
    assert_eq!(fixture.app.handle(&req).status, 429);
}

fn assign_role(fixture: &Fixture, email: &str, role: &str) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_desen-app-server"))
        .args(["assign-role", "--root"])
        .arg(&fixture.path)
        .args(["--email", email, "--role", role])
        .output()
        .unwrap()
}

#[test]
fn operator_role_assignment_preserves_live_sessions_credentials_and_private_projects() {
    let fixture = Fixture::configured(true);
    let (ada, cookie) = fixture.login("ada@example.test", None);
    let (_, other) = fixture.login("lin@example.test", None);
    let own = fixture.create_files(&cookie, &publication_files("ada/owned"));
    let foreign = fixture.create(&other);
    let id = text(&own, "id");
    let foreign_id = text(&foreign, "id");
    let record_path = fixture.path.join("auth/accounts").join(format!(
        "{}.json",
        desen_core::base::sha256::to_hex(&desen_core::base::sha256::sha256(b"ada@example.test"))
    ));
    let before = json::parse_bytes(&fs::read(&record_path).unwrap()).unwrap();
    let result = assign_role(&fixture, " ADA@example.test ", "superadmin");
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let assigned = json::parse_bytes(&result.stdout).unwrap();
    assert_eq!(text(&assigned, "role"), "superadmin");
    assert_eq!(assigned.get("id"), ada.get("id"));
    assert!(assigned.get("password_hash").is_none());
    let after = json::parse_bytes(&fs::read(&record_path).unwrap()).unwrap();
    for field in ["id", "email", "name", "password_hash"] {
        assert_eq!(after.get(field), before.get(field));
    }
    let current = fixture.app.handle(&request("GET", "/app/v1/current-user", Some(&cookie), Json::Null));
    assert_eq!(current.status, 200);
    assert_eq!(text(&value(&current), "role"), "superadmin");
    assert_eq!(text(&fixture.login("ada@example.test", None).0, "role"), "superadmin");
    let restarted = App::open(&fixture.path, Config::new(ORIGIN)).unwrap();
    let reply = restarted.handle(&request(
        "POST",
        "/app/v1/login",
        None,
        Json::Object(vec![
            ("email".into(), Json::String("ada@example.test".into())),
            ("password".into(), Json::String(PASSWORD.into())),
        ]),
    ));
    assert_eq!(reply.status, 200);
    assert_eq!(text(&value(&reply), "role"), "superadmin");
    assert_eq!(
        value(&fixture.app.handle(&request("GET", "/app/v1/projects", Some(&cookie), Json::Null))),
        Json::Array(vec![own.clone()])
    );
    for suffix in ["", "/history", "/export", "/export-link", "/export.zip", "/export-file"] {
        assert_eq!(
            fixture
                .app
                .handle(&request(
                    "GET",
                    &format!("/app/v1/projects/{foreign_id}{suffix}"),
                    Some(&cookie),
                    Json::Null
                ))
                .status,
            404
        );
    }
    assert_eq!(
        fixture
            .app
            .handle(&request(
                "PUT",
                &format!("/app/v1/projects/{foreign_id}"),
                Some(&cookie),
                Json::Object(vec![
                    ("revision".into(), foreign.get("revision").unwrap().clone()),
                    ("files".into(), encode_files(&files("stolen"))),
                ])
            ))
            .status,
        404
    );
    let publish = |project, revision| {
        request(
            "POST",
            &format!("/app/v1/projects/{project}/publish"),
            Some(&cookie),
            Json::Object(vec![("revision".into(), Json::String(revision))]),
        )
    };
    assert_eq!(fixture.app.handle(&publish(foreign_id, text(&foreign, "revision").into())).status, 404);
    assert_eq!(fixture.app.handle(&publish(id, text(&own, "revision").into())).status, 201);
    let location = fixture.path.join("accounts").join(text(&ada, "id")).join("projects").join(id);
    let store = Store::open(location).unwrap();
    assert_eq!(store.receipt().id, text(&own, "revision"));
    assert_eq!(store.read(None).unwrap(), publication_files("ada/owned"));
    let result = assign_role(&fixture, "ada@example.test", "user");
    assert!(result.status.success());
    assert_eq!(
        text(
            &value(&fixture.app.handle(&request("GET", "/app/v1/current-user", Some(&cookie), Json::Null))),
            "role"
        ),
        "user"
    );
    let stable = fs::read(&record_path).unwrap();
    assert!(!assign_role(&fixture, "ada@example.test", "administrator").status.success());
    assert!(!assign_role(&fixture, "missing@example.test", "superadmin").status.success());
    assert_eq!(fs::read(&record_path).unwrap(), stable);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(record_path).unwrap().permissions().mode() & 0o777, 0o600);
    }
}

#[test]
fn legacy_accounts_default_to_user_and_public_requests_cannot_assign_a_role() {
    let fixture = Fixture::new();
    let (_, cookie) = fixture.login("ada@example.test", None);
    let path = fixture.path.join("auth/accounts").join(format!(
        "{}.json",
        desen_core::base::sha256::to_hex(&desen_core::base::sha256::sha256(b"ada@example.test"))
    ));
    let Json::Object(mut fields) = json::parse_bytes(&fs::read(&path).unwrap()).unwrap() else {
        unreachable!()
    };
    fields.retain(|(name, _)| name != "role");
    fs::write(&path, Json::Object(fields.clone()).to_text()).unwrap();
    let current = fixture.app.handle(&request("GET", "/app/v1/current-user", Some(&cookie), Json::Null));
    assert_eq!(current.status, 200);
    assert_eq!(value(&current).get("role"), Some(&Json::String("user".into())));
    let stable = fs::read(&path).unwrap();
    for route in ["/app/v1/assign-role", "/app/v1/accounts/role"] {
        assert_eq!(
            fixture
                .app
                .handle(&request(
                    "POST",
                    route,
                    Some(&cookie),
                    Json::Object(vec![("role".into(), Json::String("superadmin".into()))])
                ))
                .status,
            404
        );
    }
    assert_eq!(fs::read(&path).unwrap(), stable);
    for role in [Json::String("administrator".into()), Json::Null, Json::Number(1.0)] {
        let mut corrupt = fields.clone();
        corrupt.push(("role".into(), role));
        fs::write(&path, Json::Object(corrupt).to_text()).unwrap();
        assert_eq!(
            fixture.app.handle(&request("GET", "/app/v1/current-user", Some(&cookie), Json::Null)).status,
            503
        );
    }
}

#[test]
fn insecure_cookie_mode_is_explicit_and_restricted_to_loopback_http() {
    for origin in ["http://public.example.test", "https://app.example.test", "http://127.0.0.1.attacker.test"]
    {
        let mut config = Config::new(origin);
        config.cookie_security = CookieSecurity::LoopbackDevelopment;
        let path =
            std::env::temp_dir().join(format!("desen-app-rejected-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        assert!(App::open(&path, config).is_err());
        assert!(!path.exists());
    }
}

#[cfg(unix)]
#[test]
fn symbolic_project_parent_and_metadata_links_are_refused() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let (user, cookie) = fixture.login("ada@example.test", None);
    let project = fixture.create(&cookie);
    let id = text(&project, "id");
    let account_root = fixture.path.join("accounts").join(text(&user, "id"));
    let metadata = account_root.join("metadata").join(format!("{id}.json"));
    let saved = fixture.path.join("saved.json");
    fs::rename(&metadata, &saved).unwrap();
    symlink(&saved, &metadata).unwrap();
    assert_ne!(
        fixture
            .app
            .handle(&request("GET", &format!("/app/v1/projects/{id}"), Some(&cookie), Json::Null))
            .status,
        200
    );
    fs::remove_file(&metadata).unwrap();
    fs::rename(saved, &metadata).unwrap();
    let projects = account_root.join("projects");
    let elsewhere = fixture.path.join("elsewhere");
    fs::rename(&projects, &elsewhere).unwrap();
    symlink(&elsewhere, &projects).unwrap();
    assert_ne!(
        fixture
            .app
            .handle(&request("GET", &format!("/app/v1/projects/{id}"), Some(&cookie), Json::Null))
            .status,
        200
    );
}

fn app_publication_files(identity: &str) -> Files {
    let files = BTreeMap::from([
        (
            "package.dsn".into(),
            format!(
                "desen 1\n\npackage {identity}\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n"
            )
            .into_bytes(),
        ),
        (
            "pages/home.dsn".into(),
            b"page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n".to_vec(),
        ),
    ]);
    let pairs = files.into_iter().collect::<Vec<_>>();
    let (package, diagnostics) = desen_core::syntax::parse_package(&pairs);
    assert!(!diagnostics.iter().any(|d| d.severity == desen_core::diag::Severity::Error), "{diagnostics:?}");
    desen_core::syntax::format_package(&package.unwrap())
        .into_iter()
        .map(|(path, text)| (path, text.into_bytes()))
        .collect()
}

#[test]
fn publish_targets_persist_with_the_project_and_reach_only_their_platforms() {
    let fixture = Fixture::configured(true);
    let (_, ada) = fixture.login("ada@example.test", None);
    let (_, lin) = fixture.login("lin@example.test", None);
    let project = fixture.create_files(&ada, &app_publication_files("ada/notes"));
    let id = text(&project, "id");
    let targets = format!("/app/v1/projects/{id}/targets");
    let choose = |cookie: &str, chosen: &str| {
        let body = Json::Object(vec![("targets".into(), json::parse(chosen).unwrap())]);
        fixture.app.handle(&request("PUT", &targets, Some(cookie), body))
    };
    let read = |cookie: &str| fixture.app.handle(&request("GET", &targets, Some(cookie), Json::Null));
    // Until the designer chooses, a project publishes for the web.
    assert_eq!(
        value(&read(&ada)),
        json::parse(r#"{"web":true,"macos_app":false,"macos_package":false,"ios":false}"#).unwrap()
    );
    assert_eq!(read(&lin).status, 404, "another account's project");
    assert_eq!(choose(&lin, r#"{"web":true,"macos_app":true,"macos_package":true,"ios":true}"#).status, 404);
    assert_eq!(choose(&ada, r#"{"web":true}"#).status, 422);
    assert_eq!(choose(&ada, r#"{"web":true,"macos_app":1,"macos_package":true,"ios":true}"#).status, 422);
    assert_eq!(fixture.app.handle(&request("POST", &targets, Some(&ada), Json::Null)).status, 405);
    let publish = |cookie: &str, revision: &Json| {
        let body = Json::Object(vec![("revision".into(), revision.clone())]);
        fixture.app.handle(&request("POST", &format!("/app/v1/projects/{id}/publish"), Some(cookie), body))
    };
    let revision = project.get("revision").unwrap().clone();
    let none = choose(&ada, r#"{"web":false,"macos_app":false,"macos_package":false,"ios":false}"#);
    assert_eq!(none.status, 200);
    assert_eq!(publish(&ada, &revision).status, 422, "nothing to publish for");
    let chosen = r#"{"web":false,"macos_app":false,"macos_package":true,"ios":true}"#;
    assert_eq!(value(&choose(&ada, chosen)), json::parse(chosen).unwrap());
    // The choice is kept with the project, beside its name: the service
    // opened again from its folder reads it for a new session.
    let reopened = App::open(&fixture.path, Config::new(ORIGIN)).unwrap();
    let (_, later) = login_at(&reopened, "ada@example.test");
    let again = reopened.handle(&request("GET", &targets, Some(&later), Json::Null));
    assert_eq!(value(&again), json::parse(chosen).unwrap());
    let listed = value(&reopened.handle(&request("GET", "/app/v1/projects", Some(&later), Json::Null)));
    let Json::Array(listed) = listed else { panic!("projects are a list") };
    assert_eq!(listed[0].get("name"), Some(&Json::String("Design".into())), "the name stays");

    // Publishing reads the targets and writes nothing to the project record.
    let record_path = fixture
        .path
        .join("accounts")
        .join(account_id(&fixture, &ada))
        .join("metadata")
        .join(format!("{id}.json"));
    let record = fs::read(&record_path).unwrap();
    let first = publish(&ada, &revision);
    assert_eq!(first.status, 201, "{}", String::from_utf8_lossy(&first.body));
    assert_eq!(fs::read(&record_path).unwrap(), record);
    let receipt = value(&first);
    assert_eq!(
        receipt.get("targets"),
        Some(&Json::Array(vec![Json::String("macos".into()), Json::String("ios".into())]))
    );
    assert_eq!(
        receipt.get("outputs"),
        Some(&json::parse(chosen).unwrap()),
        "the outputs it was published for"
    );
    let registry = desen_registry::Registry::open(fixture.path.join("registry")).unwrap();
    let bindings = br#"{"desen":1,"package":"ada/notes"}"#;
    let build = registry.register("ada/notes", "1.0.0", bindings).unwrap();
    let released = |platform| registry.released("ada/notes", "1.0.0", &build.bindings_hash, Some(platform));
    assert_eq!(released("ios").unwrap().version, text(&receipt, "version"));
    assert_eq!(released("macos").unwrap().version, text(&receipt, "version"));
    assert!(released("web").is_err(), "the web was not chosen");

    // A record the service cannot read publishes nothing.
    fs::write(&record_path, br#"{"name":"Design","targets":{"web":"yes"}}"#).unwrap();
    assert_eq!(publish(&ada, &revision).status, 500);
    assert_eq!(registry.get("ada/notes", None).unwrap().version, text(&receipt, "version"), "no new version");
    fs::write(&record_path, &record).unwrap();

    // The published archive is the account's real output to download, by its identity and version.
    let archive = |cookie: &str, identity: &str, version: &str| {
        let target = format!("/app/v1/publications/{identity}/{version}/archive-file");
        fixture.app.handle(&request("GET", &target, Some(cookie), Json::Null))
    };
    let downloaded = archive(&ada, "ada/notes", text(&receipt, "version"));
    assert_eq!(downloaded.status, 200, "{}", String::from_utf8_lossy(&downloaded.body));
    let downloaded = value(&downloaded);
    assert_eq!(text(&downloaded, "name"), format!("ada-notes-{}.dsnpkg", text(&receipt, "version")));
    let bytes =
        |file: &Json| desen_core::base::base64::decode(text(file.get("content").unwrap(), "data")).unwrap();
    let first_archive = registry.get("ada/notes", Some(text(&receipt, "version"))).unwrap().archive;
    assert_eq!(bytes(&downloaded), first_archive);
    assert_eq!(archive(&lin, "ada/notes", text(&receipt, "version")).status, 404, "another account");
    assert_eq!(archive(&ada, "ada/notes", "9.9.9").status, 404, "a version that is not there");
    assert_eq!(archive(&ada, "ada/missing", "1.0.0").status, 404);
    assert_eq!(
        fixture
            .app
            .handle(&request("GET", "/app/v1/publications/ada/notes/1.0.0", Some(&ada), Json::Null))
            .status,
        404
    );
    let post = request(
        "POST",
        &format!("/app/v1/publications/ada/notes/{}/archive-file", text(&receipt, "version")),
        Some(&ada),
        Json::Null,
    );
    assert_eq!(fixture.app.handle(&post).status, 405);

    // The project then publishes as another package: the first one's archive stays its own.
    let renamed = app_publication_files("ada/other");
    let body =
        Json::Object(vec![("revision".into(), revision.clone()), ("files".into(), encode_files(&renamed))]);
    let saved = fixture.app.handle(&request("PUT", &format!("/app/v1/projects/{id}"), Some(&ada), body));
    assert_eq!(saved.status, 200, "{}", String::from_utf8_lossy(&saved.body));
    let other = publish(&ada, value(&saved).get("revision").unwrap());
    assert_eq!(other.status, 201, "{}", String::from_utf8_lossy(&other.body));
    assert_eq!(text(&value(&other), "identity"), "ada/other");
    assert_eq!(text(&value(&other), "version"), text(&receipt, "version"), "both start at the same version");
    assert_eq!(bytes(&value(&archive(&ada, "ada/notes", text(&receipt, "version")))), first_archive);
    let other_archive = registry.get("ada/other", Some(text(&value(&other), "version"))).unwrap().archive;
    assert_eq!(bytes(&value(&archive(&ada, "ada/other", text(&value(&other), "version")))), other_archive);
    assert_ne!(first_archive, other_archive);
}

/// Signs in to `app` (a service opened again from the same folder).
fn login_at(app: &App, email: &str) -> (Json, String) {
    let reply = app.handle(&request(
        "POST",
        "/app/v1/login",
        None,
        Json::Object(vec![
            ("email".into(), Json::String(email.into())),
            ("password".into(), Json::String(PASSWORD.into())),
        ]),
    ));
    assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
    let cookie =
        reply.headers.iter().find(|(name, _)| name == "Set-Cookie").unwrap().1.split(';').next().unwrap();
    (value(&reply), cookie.to_owned())
}

fn account_id(fixture: &Fixture, cookie: &str) -> String {
    let user = value(&fixture.app.handle(&request("GET", "/app/v1/current-user", Some(cookie), Json::Null)));
    text(&user, "id").to_owned()
}

#[test]
fn export_links_download_without_credentials_but_expire_and_revoke_with_the_session() {
    let fixture = Fixture::new();
    let (_, cookie) = fixture.login("ada@example.test", None);
    let project = fixture.create(&cookie);
    let target = format!("/app/v1/projects/{}", text(&project, "id"));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let link_request = request("GET", &format!("{target}/export-link"), Some(&cookie), Json::Null);
    let link = value(&fixture.app.handle_at(&link_request, now));
    let url = text(&link, "url");
    let path = url.strip_prefix(ORIGIN).unwrap();
    let mut download = request("GET", path, None, Json::Null);
    download.headers.remove("origin");
    download.headers.insert("sec-fetch-site".into(), "same-origin".into());
    assert!(fixture.app.preflight(&download).is_ok());
    let mut upload = download.clone();
    upload.method = "POST".into();
    upload.headers.insert("origin".into(), ORIGIN.into());
    assert_eq!(fixture.app.preflight(&upload).unwrap_err().status, 405);
    let zip = fixture.app.handle_at(&download, now);
    assert_eq!(zip.status, 200, "a URL save deliberately sends no account cookie");
    assert!(zip.body.starts_with(b"PK"));
    assert_eq!(fixture.app.handle_at(&download, now + 5 * 60_000).status, 404);
    // A capability is scoped to one immutable project head, not general API access.
    let link = value(&fixture.app.handle_at(&link_request, now));
    download.target = text(&link, "url").strip_prefix(ORIGIN).unwrap().into();
    let saved = fixture.app.handle_at(
        &request(
            "PUT",
            &target,
            Some(&cookie),
            Json::Object(vec![
                ("revision".into(), project.get("revision").unwrap().clone()),
                ("files".into(), encode_files(&files("next"))),
            ]),
        ),
        now,
    );
    assert_eq!(saved.status, 200);
    assert_eq!(fixture.app.handle_at(&download, now).status, 409);
    let link = value(&fixture.app.handle_at(&link_request, now));
    download.target = text(&link, "url").strip_prefix(ORIGIN).unwrap().into();
    assert_eq!(fixture.app.handle_at(&download, now).status, 200);
    assert_eq!(fixture.app.handle_at(&request("GET", &target, None, Json::Null), now).status, 401);
    let mut foreign = download.clone();
    foreign.headers.insert("origin".into(), "https://foreign.example.test".into());
    assert_eq!(fixture.app.handle_at(&foreign, now).status, 403);
    assert_eq!(
        fixture.app.handle_at(&request("POST", "/app/v1/logout", Some(&cookie), Json::Null), now).status,
        204
    );
    assert_eq!(fixture.app.handle_at(&download, now).status, 401);
    assert_eq!(fixture.app.handle_at(&download, now).status, 404);
}
