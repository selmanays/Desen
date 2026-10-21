#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use desen_core::base::{
    base64,
    json::{self, Json},
    sha256,
};
use desen_registry::{
    PublicationStage, Registry, archive_files,
    http::{Options, Server},
};
use desen_store::Files;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "desen-registry-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn source(app: bool, extra: &[(&str, &str)]) -> Files {
    let manifest = format!(
        "desen 1\n\npackage acme/product\n  version: \"0.0.0\"\n  engine: \"1.0\"\n{}",
        if app { "  entry: home\n" } else { "" }
    );
    let mut files: BTreeMap<String, Vec<u8>> =
        BTreeMap::from([("package.dsn".into(), manifest.into_bytes())]);
    if app {
        files.insert(
            "pages/home.dsn".into(),
            b"page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n".to_vec(),
        );
    }
    for (path, text) in extra {
        files.insert((*path).into(), text.as_bytes().to_vec());
    }
    let pairs = files.iter().map(|(path, bytes)| (path.clone(), bytes.clone())).collect::<Vec<_>>();
    let (package, diagnostics) = desen_core::syntax::parse_package(&pairs);
    assert!(
        !diagnostics.iter().any(|diagnostic| diagnostic.severity == desen_core::diag::Severity::Error),
        "{diagnostics:#?}"
    );
    for (path, text) in desen_core::syntax::format_package(&package.unwrap()) {
        files.insert(path, text.into_bytes());
    }
    files
}

fn library(size: u32) -> Files {
    source(
        false,
        &[(
            "templates/card.dsn",
            &format!("thing card\n  geometry.size: {size}\n  structure.template: true\n"),
        )],
    )
}

#[test]
fn publication_is_canonical_source_and_versions_are_immutable() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let source = library(100);
    let first = registry.publish(&source).unwrap();
    assert_eq!(first.version, "1.0.0");
    assert_eq!(first.engine, "1.0");
    assert_eq!(first.hash, sha256::to_hex(&sha256::sha256(&first.archive)));
    let files = archive_files(&first.archive).unwrap();
    assert!(std::str::from_utf8(&files["package.dsn"]).unwrap().contains("version: \"1.0.0\""));
    assert!(
        std::str::from_utf8(&source["package.dsn"]).unwrap().contains("version: \"0.0.0\""),
        "caller working-copy mutation belongs to its designed workflow"
    );
    let second = registry.publish(&library(120)).unwrap();
    assert_eq!(second.version, "1.0.1");
    assert_eq!(registry.get("acme/product", Some("1.0.0")).unwrap(), first);
    assert_eq!(registry.get("acme/product", None).unwrap(), second);
    assert!(registry.get("acme/missing", None).is_err());
}

#[test]
fn rejected_delivery_boundaries_cannot_commit_first_or_later_publications() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let reject = |_: &desen_registry::Publication| {
        Err(desen_registry::Error::Invalid("receipt exceeds delivery boundary".into()))
    };
    assert!(registry.publish_if(&library(100), reject).is_err());
    assert!(registry.get("acme/product", None).is_err());
    let first = registry.publish(&library(100)).unwrap();
    assert!(registry.publish_if(&library(120), reject).is_err());
    assert_eq!(registry.get("acme/product", None).unwrap(), first);
    assert_eq!(registry.publish(&library(120)).unwrap().version, "1.0.1");
}

#[test]
fn template_additions_are_minor_and_removals_are_major() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    registry.publish(&library(100)).unwrap();
    let extra = source(
        false,
        &[
            ("templates/card.dsn", "thing card\n  structure.template: true\n"),
            ("templates/tag.dsn", "thing tag\n  structure.template: true\n"),
        ],
    );
    assert_eq!(registry.publish(&extra).unwrap().version, "1.1.0");
    assert_eq!(registry.publish(&library(100)).unwrap().version, "2.0.0");
}

#[test]
fn template_parameter_widening_is_minor_and_bind_or_required_changes_are_major() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let parameter = |ty: &str| {
        source(
            false,
            &[(
                "templates/card.dsn",
                &format!(
                    "thing card\n  structure.template: true\n  structure.parameters: {{ $kind: {ty} }}\n"
                ),
            )],
        )
    };
    registry.publish(&parameter("small?")).unwrap();
    assert_eq!(registry.publish(&parameter("(small | large)?")).unwrap().version, "1.1.0");
    assert_eq!(registry.publish(&parameter("small")).unwrap().version, "2.0.0");
    assert_eq!(registry.publish(&parameter("bind small")).unwrap().version, "3.0.0");
}

#[test]
fn contract_request_and_response_variance_follow_their_opposite_directions() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let contract = |request: &str, response: &str| {
        source(true, &[("contract.dsn", &format!("data read(kind: {request}): {response}\n"))])
    };
    registry.publish(&contract("small | large", "small")).unwrap();
    assert_eq!(registry.publish(&contract("small", "small | large")).unwrap().version, "1.1.0");
    assert_eq!(registry.publish(&contract("small | large", "small | large")).unwrap().version, "2.0.0");
    assert_eq!(registry.publish(&contract("small | large", "small")).unwrap().version, "3.0.0");
}

#[test]
fn named_recursive_contract_types_are_compared_in_their_own_package_environments() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let contract = |field: &str| {
        source(true, &[("contract.dsn", &format!("type Result\n  value: {field}\n\ndata read(): Result\n"))])
    };
    registry.publish(&contract("small")).unwrap();
    assert_eq!(registry.publish(&contract("small | large")).unwrap().version, "1.1.0");
    assert_eq!(registry.publish(&contract("small")).unwrap().version, "2.0.0");
}

#[test]
fn public_type_optional_fields_are_minor_and_required_fields_are_major() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let typed = |extra: &str| source(false, &[("types.dsn", &format!("type Item\n  label: text\n{extra}"))]);
    registry.publish(&typed("")).unwrap();
    assert_eq!(registry.publish(&typed("  note: text?\n")).unwrap().version, "1.1.0");
    assert_eq!(registry.publish(&typed("  note: text\n")).unwrap().version, "2.0.0");
}

#[test]
fn publication_rejects_invalid_noncanonical_and_entryless_app_drafts() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let mut invalid = library(100);
    invalid.insert(
        "templates/card.dsn".into(),
        b"thing card\n  structure.template: true\n  layout.flow: invalid\n".to_vec(),
    );
    assert!(registry.publish(&invalid).is_err());
    let mut spacing = library(100);
    spacing.get_mut("package.dsn").unwrap().extend_from_slice(b"\n");
    assert!(registry.publish(&spacing).unwrap_err().to_string().contains("D6201"));
    let entryless =
        source(false, &[("pages/home.dsn", "page home\n\nthing home\n  structure.screen: true\n")]);
    assert!(registry.publish(&entryless).unwrap_err().to_string().contains("D6112"));
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0, "failed validation cannot create a publication");
}

#[test]
fn pins_are_vendored_from_verified_immutable_publications() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let child = registry.publish(&library(100)).unwrap();
    let mut host = source(false, &[]);
    host.insert("package.dsn".into(), b"desen 1\n\npackage acme/host\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  uses\n    product: \"acme/product@1.0.0\"\n".to_vec());
    let host_publication = registry.publish(&host).unwrap();
    let host_files = archive_files(&host_publication.archive).unwrap();
    for (path, bytes) in archive_files(&child.archive).unwrap() {
        assert_eq!(host_files[&format!("packages/product/{path}")], bytes);
    }
    let mut tampered = host_files;
    tampered.insert(
        "packages/product/templates/card.dsn".into(),
        b"thing card\n  structure.template: true\n".to_vec(),
    );
    assert!(registry.publish(&tampered).unwrap_err().to_string().contains("D6111"));
    let missing = String::from_utf8(host["package.dsn"].clone()).unwrap().replace("1.0.0", "9.0.0");
    host.insert("package.dsn".into(), missing.into_bytes());
    assert!(registry.publish(&host).unwrap_err().to_string().contains("D6111"));
}

#[test]
fn concurrent_publications_receive_distinct_versions_and_hashes() {
    let temp = Temp::new();
    let registry = Arc::new(Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap());
    let tasks = (0..4)
        .map(|_| {
            let registry = registry.clone();
            std::thread::spawn(move || registry.publish(&library(100)).unwrap())
        })
        .collect::<Vec<_>>();
    let publications = tasks.into_iter().map(|task| task.join().unwrap()).collect::<Vec<_>>();
    let mut versions =
        publications.iter().map(|publication| publication.version.as_str()).collect::<Vec<_>>();
    versions.sort();
    assert_eq!(versions, ["1.0.0", "1.0.1", "1.0.2", "1.0.3"]);
    for publication in publications {
        assert_eq!(registry.get("acme/product", Some(&publication.version)).unwrap(), publication);
    }
}

#[test]
fn separate_registry_instances_hold_the_publication_boundary_through_commit() {
    use std::sync::mpsc;
    use std::time::Duration;

    let temp = Temp::new();
    let first_registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let operator_registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let (entered, wait_entered) = mpsc::channel();
    let (release, wait_release) = mpsc::channel();
    let first = std::thread::spawn(move || {
        first_registry.publish_if(&library(100), |_| {
            assert!(!first_registry.contains("acme/product")?);
            entered.send(()).unwrap();
            wait_release.recv_timeout(Duration::from_secs(10)).unwrap();
            Ok(())
        })
    });
    wait_entered.recv_timeout(Duration::from_secs(10)).unwrap();
    let (started, wait_started) = mpsc::channel();
    let (operator_entered, wait_operator) = mpsc::channel();
    let operator = std::thread::spawn(move || {
        started.send(()).unwrap();
        operator_registry.publish_if(&library(120), |_| {
            operator_entered.send(()).unwrap();
            Ok(())
        })
    });
    wait_started.recv_timeout(Duration::from_secs(10)).unwrap();
    let raced = wait_operator.recv_timeout(Duration::from_millis(500));
    release.send(()).unwrap();
    let first = first.join().unwrap();
    let operator = operator.join().unwrap();
    assert!(raced.is_err(), "another Registry crossed the accept/commit boundary");
    let first = first.unwrap();
    let operator = operator.unwrap();
    assert_eq!(first.version, "1.0.0");
    assert_eq!(operator.version, "1.0.1");
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    assert_eq!(registry.get("acme/product", Some("1.0.0")).unwrap(), first);
    assert_eq!(registry.get("acme/product", None).unwrap(), operator);
}

#[test]
fn failed_storage_commit_does_not_replace_the_last_published_version() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let first = registry.publish(&library(100)).unwrap();
    let location = temp.0.join(sha256::to_hex(&sha256::sha256(b"acme/product")));
    let index = fs::read(location.join("history/index.json")).unwrap();
    fs::write(location.join("history/pending.json"), b"broken journal").unwrap();
    assert!(registry.publish(&library(120)).is_err());
    assert_eq!(fs::read(location.join("history/index.json")).unwrap(), index);
    fs::remove_file(location.join("history/pending.json")).unwrap();
    assert_eq!(registry.get("acme/product", None).unwrap(), first);
}

#[test]
fn corrupted_publications_fail_integrity_checks() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let publication = registry.publish(&library(100)).unwrap();
    let location = temp.0.join(sha256::to_hex(&sha256::sha256(b"acme/product")));
    fs::write(location.join("history/objects").join(publication.hash), b"corrupt").unwrap();
    assert!(registry.get("acme/product", None).is_err());
}

fn encoded(source: &Files) -> Vec<u8> {
    Json::Object(vec![(
        "files".into(),
        Json::Object(
            source
                .iter()
                .map(|(path, bytes)| {
                    (
                        path.clone(),
                        Json::Object(vec![
                            ("name".into(), Json::String(path.rsplit('/').next().unwrap().into())),
                            ("type".into(), Json::String("text/plain".into())),
                            ("data".into(), Json::String(base64::encode(bytes))),
                        ]),
                    )
                })
                .collect(),
        ),
    )])
    .to_text()
    .into_bytes()
}

fn exchange(
    options: &Options,
    method: &str,
    target: &str,
    authenticated: bool,
    body: &[u8],
    extra: &str,
) -> (u16, Vec<u8>) {
    let (_, status, response) = exchange_at(options, method, target, authenticated, body, extra);
    (status, response)
}

fn exchange_at(
    options: &Options,
    method: &str,
    target: &str,
    authenticated: bool,
    body: &[u8],
    extra: &str,
) -> (SocketAddr, u16, Vec<u8>) {
    let server = Server::bind(options).unwrap();
    let address = server.local_addr().unwrap();
    let worker = std::thread::spawn(move || server.serve_one().unwrap());
    let mut client = TcpStream::connect(address).unwrap();
    let auth = if authenticated { "Authorization: Bearer 0123456789abcdef0123456789abcdef\r\n" } else { "" };
    write!(client, "{method} {target} HTTP/1.1\r\nHost: {address}\r\n{auth}{extra}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
    client.write_all(body).unwrap();
    let mut response = Vec::new();
    client.read_to_end(&mut response).unwrap();
    worker.join().unwrap();
    let split = response.windows(4).position(|part| part == b"\r\n\r\n").unwrap();
    let header = std::str::from_utf8(&response[..split]).unwrap();
    let status = header.split(' ').nth(1).unwrap().parse().unwrap();
    (address, status, response[split + 4..].to_vec())
}

#[test]
fn registry_serves_only_explicit_native_cli_release_files() {
    let temp = Temp::new();
    let releases = temp.0.join("cli-release");
    let version = releases.join("releases/1.0.0-beta.8");
    fs::create_dir_all(&version).unwrap();
    fs::write(releases.join("install.sh"), b"#!/bin/sh\n").unwrap();
    fs::write(version.join("manifest.json"), b"{\"version\":\"1.0.0-beta.8\"}").unwrap();
    fs::write(version.join("SHA256SUMS"), b"checksums\n").unwrap();
    fs::write(version.join("desen-1.0.0-beta.8-aarch64-apple-darwin.tar.gz"), b"archive").unwrap();
    fs::write(version.join("operator-secret"), b"secret").unwrap();
    let token = temp.0.join("token");
    fs::write(&token, "0123456789abcdef0123456789abcdef").unwrap();
    let args = [
        "--root",
        temp.0.join("store").to_str().unwrap(),
        "--token-file",
        token.to_str().unwrap(),
        "--cli-releases",
        releases.to_str().unwrap(),
        "--port",
        "0",
    ]
    .map(str::to_owned);
    let options = Options::parse(&args).unwrap();
    for (path, bytes) in [
        ("/install.sh", b"#!/bin/sh\n".as_slice()),
        ("/releases/1.0.0-beta.8/manifest.json", b"{\"version\":\"1.0.0-beta.8\"}".as_slice()),
        ("/releases/1.0.0-beta.8/SHA256SUMS", b"checksums\n".as_slice()),
        ("/releases/1.0.0-beta.8/desen-1.0.0-beta.8-aarch64-apple-darwin.tar.gz", b"archive".as_slice()),
    ] {
        assert_eq!(exchange(&options, "GET", path, false, b"", ""), (200, bytes.to_vec()));
        assert_eq!(exchange(&options, "HEAD", path, false, b"", ""), (200, Vec::new()));
    }
    for path in [
        "/releases/1.0.0-beta.8/operator-secret",
        "/releases/../token",
        "/releases/01.0.0/manifest.json",
        "/releases/1.0.0-beta.8/desen-2.0.0-aarch64-apple-darwin.tar.gz",
        "/releases/1.0.0-beta.8/%2e%2e/token",
    ] {
        assert_eq!(exchange(&options, "GET", path, false, b"", "").0, 404, "{path}");
    }
    let disabled = Options { cli_releases: None, ..options.clone() };
    assert_eq!(exchange(&disabled, "GET", "/install.sh", false, b"", "").0, 404);
    #[cfg(unix)]
    {
        fs::remove_file(version.join("SHA256SUMS")).unwrap();
        std::os::unix::fs::symlink(&token, version.join("SHA256SUMS")).unwrap();
        assert_eq!(exchange(&options, "GET", "/releases/1.0.0-beta.8/SHA256SUMS", false, b"", "").0, 404);
    }
}

#[test]
fn publication_receipt_returns_the_bound_registry_without_changing_immutable_metadata() {
    let temp = Temp::new();
    let token_file = temp.0.join("token.txt");
    fs::write(&token_file, "0123456789abcdef0123456789abcdef").unwrap();
    let options = Options {
        root: temp.0.join("data"),
        web: None,
        cli_releases: None,
        package: None,
        token_file,
        port: 0,
        public_url: None,
        origin: None,
    };
    let (address, status, receipt) =
        exchange_at(&options, "POST", "/v1/publications", true, &encoded(&library(100)), "");
    assert_eq!(status, 201, "{}", String::from_utf8_lossy(&receipt));
    assert_ne!(address.port(), 0);
    let receipt = json::parse_bytes(&receipt).unwrap();
    assert_eq!(receipt.get("registry"), Some(&Json::String(format!("http://{address}/"))));
    let stored = Registry::open(&options.root).unwrap().get("acme/product", Some("0.1.0")).unwrap();
    assert!(stored.metadata().get("registry").is_none(), "the service address is a transport receipt");
}

#[test]
fn public_registry_urls_require_safe_https_prefixes() {
    for url in [
        "https://registry.example",
        "https://registry.example/",
        "https://registry.example/desen/",
        "HTTPS://registry.example:443/team-a/desen",
        "https://registry.example/a_b~c/%E2%82%AC/",
    ] {
        let args = ["--token-file", "unused", "--public-url", url].map(str::to_owned);
        assert!(Options::parse(&args).is_ok(), "{url}");
    }
    for url in [
        "http://registry.example/",
        "//registry.example/",
        "https:///desen/",
        "https://user:secret@registry.example/",
        "https://registry.example/?token=secret",
        "https://registry.example/#fragment",
        "https://registry.example/with space/",
        "https://registry.example/\n",
        "https://registry.example/$(command)/",
        "https://registry.example/`command`/",
        "https://registry.example/';command/",
        "https://registry.example/a&b/",
        "https://registry.example/a\\b/",
        "https://registry.example:/",
        "https://registry.example:65536/",
        "https://registry.example:443:444/",
        "https://-registry.example/",
        "https://registry..example/",
        "https://registry.example/%ZZ/",
        "https://registry.example/%A/",
    ] {
        let args = ["--token-file", "unused", "--public-url", url].map(str::to_owned);
        assert!(Options::parse(&args).is_err(), "{url}");
    }
}

#[test]
fn publication_receipt_uses_the_explicit_https_registry_prefix() {
    let temp = Temp::new();
    let token_file = temp.0.join("token.txt");
    fs::write(&token_file, "0123456789abcdef0123456789abcdef").unwrap();
    let args = vec![
        "--root".into(),
        temp.0.join("data").to_str().unwrap().into(),
        "--token-file".into(),
        token_file.to_str().unwrap().into(),
        "--port".into(),
        "0".into(),
        "--public-url".into(),
        "https://registry.example:443/team-a/desen".into(),
    ];
    let options = Options::parse(&args).unwrap();
    let (address, status, receipt) =
        exchange_at(&options, "POST", "/v1/publications", true, &encoded(&library(100)), "");
    assert!(address.ip().is_loopback());
    assert_ne!(address.port(), 0);
    assert_eq!(status, 201, "{}", String::from_utf8_lossy(&receipt));
    let receipt = json::parse_bytes(&receipt).unwrap();
    assert_eq!(
        receipt.get("registry"),
        Some(&Json::String("https://registry.example:443/team-a/desen/".into()))
    );
    assert_eq!(
        exchange(
            &options,
            "GET",
            "/v1/packages/acme/product",
            false,
            &[],
            "Origin: https://registry.example\r\n"
        )
        .0,
        403
    );
}

#[test]
fn a_configured_page_origin_is_accepted_exactly_and_every_other_origin_still_refused() {
    for origin in [
        "http://127.0.0.1:8000",
        "http://localhost",
        "http://[::1]:8000",
        "https://desen.app",
        "https://a-b.example:8443",
        "https://[::1]:8443",
    ] {
        let args = ["--token-file", "unused", "--origin", origin].map(str::to_owned);
        assert_eq!(Options::parse(&args).unwrap().origin.as_deref(), Some(origin));
    }
    for origin in [
        "*",
        "null",
        "http://example.com",
        "http://127.0.0.2:8000",
        "HTTP://127.0.0.1:8000",
        "https://Desen.app",
        "https://desen.app/",
        "https://desen.app/path",
        "https://desen.app?query",
        "https://desen.app#fragment",
        "https://user@desen.app",
        "https://*.desen.app",
        "https://desen.app:443",
        "http://127.0.0.1:80",
        "https://desen.app:",
        "https://desen.app:08443",
        "https://desen.app:+8443",
        "https://desen.app:65536",
        "https://-desen.app",
        "https://desen..app",
        "https://[2001:db8::1]",
        "desen.app",
    ] {
        let args = ["--token-file", "unused", "--origin", origin].map(str::to_owned);
        assert!(Options::parse(&args).is_err(), "{origin}");
    }
    let temp = Temp::new();
    let token_file = temp.0.join("token.txt");
    fs::write(&token_file, "0123456789abcdef0123456789abcdef").unwrap();
    let options = Options {
        root: temp.0.join("data"),
        web: None,
        cli_releases: None,
        package: None,
        token_file,
        port: 0,
        public_url: None,
        origin: Some("http://127.0.0.1:8000".into()),
    };
    // The page's origin passes the guard (an unknown package is then 404);
    // any other origin, a near one included, stays refused.
    let lookup = |origin: &str| {
        exchange(&options, "GET", "/v1/packages/acme/missing", false, &[], &format!("Origin: {origin}\r\n")).0
    };
    assert_eq!(lookup("http://127.0.0.1:8000"), 404);
    for origin in [
        "http://127.0.0.1:8001",
        "http://localhost:8000",
        "https://127.0.0.1:8000",
        "https://foreign.example",
        "null",
    ] {
        assert_eq!(lookup(origin), 403, "{origin}");
    }
    let body = encoded(&library(100));
    let publish = |origin: &str| {
        exchange(&options, "POST", "/v1/publications", false, &body, &format!("Origin: {origin}\r\n")).0
    };
    assert_eq!(publish("http://127.0.0.1:8000"), 401, "the page's origin carries no token");
    let invalid = Options { origin: Some("https://desen.app/".into()), ..options.clone() };
    assert!(Server::bind(&invalid).is_err(), "a literal Options is checked as the flag is");
}

#[test]
fn real_http_publication_authorizes_and_distribution_returns_a_verified_archive() {
    let temp = Temp::new();
    let token_file = temp.0.join("token.txt");
    fs::write(&token_file, "0123456789abcdef0123456789abcdef").unwrap();
    let options = Options {
        root: temp.0.join("data"),
        web: None,
        cli_releases: None,
        package: None,
        token_file,
        port: 0,
        public_url: None,
        origin: None,
    };
    let body = encoded(&library(100));
    assert_eq!(exchange(&options, "POST", "/v1/publications", false, &body, "").0, 401);
    assert_eq!(
        exchange(&options, "POST", "/v1/publications", true, &body, "Origin: https://foreign.example\r\n").0,
        403
    );
    let (status, receipt) = exchange(&options, "POST", "/v1/publications", true, &body, "");
    assert_eq!(status, 201, "{}", String::from_utf8_lossy(&receipt));
    let receipt = json::parse_bytes(&receipt).unwrap();
    assert_eq!(receipt.get("version"), Some(&Json::String("0.1.0".into())));
    let (status, payload) = exchange(&options, "GET", "/v1/packages/acme/product", false, &[], "");
    assert_eq!(status, 200);
    let payload = json::parse_bytes(&payload).unwrap();
    let Json::String(data) = payload.get("archive").unwrap().get("data").unwrap() else {
        panic!("missing archive data");
    };
    let archive = base64::decode(data).unwrap();
    assert_eq!(payload.get("hash"), Some(&Json::String(sha256::to_hex(&sha256::sha256(&archive)))));
    assert!(archive_files(&archive).unwrap().contains_key("templates/card.dsn"));
    assert_eq!(exchange(&options, "GET", "/v1/packages/acme/missing", false, &[], "").0, 404);
}

#[test]
fn malformed_file_json_is_rejected_before_publication() {
    assert!(
        desen_registry::http::decode_files(
            br#"{"files":{"a":{"name":"a","type":"text/plain","data":"YQ"}}}"#
        )
        .is_err()
    );
    assert!(desen_registry::http::decode_files(br#"{"files":{"a":{"name":"a","type":"text/plain","data":"YQ=="},"a":{"name":"a","type":"text/plain","data":"Yg=="}}}"#).is_err());
}

fn app_with_actions(second: bool) -> Files {
    source(
        true,
        &[
            (
                "contract.dsn",
                if second {
                    "action submit(order: text): none\n\naction ship(): none\n"
                } else {
                    "action submit(order: text): none\n"
                },
            ),
            (
                "pages/home.dsn",
                if second {
                    "page home\n\nthing home\n  geometry.size: 100\n  interaction.pointer.click: [invoke submit(order: \"x\"), invoke ship()]\n  structure.screen: true\n"
                } else {
                    "page home\n\nthing home\n  geometry.size: 100\n  interaction.pointer.click: invoke submit(order: \"x\")\n  structure.screen: true\n"
                },
            ),
        ],
    )
}

#[test]
fn registered_builds_keep_the_latest_compatible_release_across_restart() {
    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let first = registry.publish(&app_with_actions(false)).unwrap();
    let bindings = br#"{"desen":1,"package":"acme/product","api":"https://api.example","actions":{"submit":{"post":"/orders"}}}"#;
    let registered = registry.register("acme/product", "1.0.0", bindings).unwrap();
    assert_eq!(registry.register("acme/product", "1.0.0", bindings).unwrap(), registered);
    let compatible = registry.publish(&app_with_actions(false)).unwrap();
    assert_ne!(first.version, compatible.version);
    let incompatible = registry.publish(&app_with_actions(true)).unwrap();
    assert_ne!(compatible.version, incompatible.version);
    assert_eq!(
        registry.released("acme/product", "1.0.0", &registered.bindings_hash, None).unwrap(),
        compatible
    );
    drop(registry);
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    assert_eq!(
        registry.released("acme/product", "1.0.0", &registered.bindings_hash, None).unwrap(),
        compatible
    );
    assert!(registry.released("acme/product", "1.0.0", &"0".repeat(64), None).is_err());
    let old_engine = registry.register("acme/product", "0.9.0", bindings).unwrap();
    assert!(registry.released("acme/product", "0.9.0", &old_engine.bindings_hash, None).is_err());
    assert!(
        registry
            .register("acme/product", "1.0.0", br#"{"package":"acme/product","package":"acme/product"}"#)
            .is_err()
    );
    let complete = br#"{"desen":1,"package":"acme/product","api":"https://api.example","actions":{"submit":{"post":"/orders"},"ship":{"post":"/ship"}}}"#;
    let registered = registry.register("acme/product", "1.0.0", complete).unwrap();
    assert_eq!(
        registry.released("acme/product", "1.0.0", &registered.bindings_hash, None).unwrap(),
        incompatible
    );
    registry.publish(&library(120)).unwrap();
    assert_eq!(
        registry.released("acme/product", "1.0.0", &registered.bindings_hash, None).unwrap(),
        incompatible
    );
}

#[test]
fn a_publication_reaches_only_the_platforms_it_was_published_for() {
    use desen_shell::update::{Build, Lookup, Platform, lookup_answer};

    let temp = Temp::new();
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    let bindings = br#"{"desen":1,"package":"acme/product","api":"https://api.example","actions":{"submit":{"post":"/orders"}}}"#;
    let targets = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    let web = registry.publish_for(&app_with_actions(false), Some(&targets(&["web"])), |_| Ok(())).unwrap();
    assert_eq!(web.targets, Some(targets(&["web"])));
    let build = registry.register("acme/product", "1.0.0", bindings).unwrap();
    let released = |platform| registry.released("acme/product", "1.0.0", &build.bindings_hash, platform);
    assert_eq!(released(Some("web")).unwrap(), web);
    assert!(matches!(released(Some("ios")), Err(desen_registry::Error::Missing(_))), "not published for iOS");
    assert_eq!(released(None).unwrap(), web, "a lookup without a platform, as `desen pull`, takes it");
    let both =
        registry.publish_for(&app_with_actions(false), Some(&targets(&["web", "ios"])), |_| Ok(())).unwrap();
    assert_eq!(
        (released(Some("ios")).unwrap(), released(Some("web")).unwrap()),
        (both.clone(), both.clone())
    );
    assert!(released(Some("macos")).is_err());
    // A newer web-only publication does not take iOS's release away.
    let newer = registry.publish_for(&app_with_actions(false), Some(&targets(&["web"])), |_| Ok(())).unwrap();
    assert_eq!((released(Some("ios")).unwrap(), released(Some("web")).unwrap()), (both, newer.clone()));
    // A publication that chose no targets reaches every platform, as before targets.
    let every = registry.publish(&app_with_actions(false)).unwrap();
    assert_eq!((every.targets.clone(), released(Some("macos")).unwrap()), (None, every.clone()));
    // Targets are kept with the publication.
    drop(registry);
    let registry = Registry::open_with_stage(&temp.0, PublicationStage::Stable).unwrap();
    assert_eq!(registry.get("acme/product", Some(&newer.version)).unwrap().targets, Some(targets(&["web"])));
    assert!(registry.released("acme/product", "1.0.0", &build.bindings_hash, Some("android")).is_err());
    for invalid in [targets(&["android"]), targets(&["web", "web"]), targets(&["Web"])] {
        assert!(
            registry.publish_for(&app_with_actions(false), Some(&invalid), |_| Ok(())).is_err(),
            "{invalid:?}"
        );
    }

    // Over HTTP: the publication names its targets; an installed build names its platform.
    let token_file = temp.0.join("token.txt");
    fs::write(&token_file, "0123456789abcdef0123456789abcdef").unwrap();
    let options = Options {
        root: temp.0.clone(),
        web: None,
        cli_releases: None,
        package: None,
        token_file,
        port: 0,
        public_url: None,
        origin: None,
    };
    let mut body = encoded(&app_with_actions(false));
    body.pop();
    body.extend_from_slice(br#","targets":["macos"]}"#);
    let (status, receipt) = exchange(&options, "POST", "/v1/publications", true, &body, "");
    assert_eq!(status, 201, "{}", String::from_utf8_lossy(&receipt));
    let receipt = json::parse_bytes(&receipt).unwrap();
    assert_eq!(receipt.get("targets"), Some(&Json::Array(vec![Json::String("macos".into())])));
    const AT: &str = "http://127.0.0.1:1/";
    let look = |platform| {
        let build = Build::new(AT, bindings.to_vec(), platform).unwrap();
        let request = build.lookup();
        let target = format!("/{}", request.url.strip_prefix(AT).unwrap());
        let (status, body) = exchange(&options, "POST", &target, false, &request.body, "");
        lookup_answer(&build, status, &body).unwrap()
    };
    let Lookup::Released(on_mac) = look(Platform::Macos) else { panic!("macOS gets its release") };
    assert_eq!(Some(&Json::String(on_mac.version.clone())), receipt.get("version"));
    let Lookup::Released(on_ios) = look(Platform::Ios) else { panic!("iOS keeps its own") };
    assert_ne!(on_ios.version, on_mac.version);
    let mut bad = body.clone();
    bad.truncate(bad.len() - br#","targets":["macos"]}"#.len());
    bad.extend_from_slice(br#","targets":["android"]}"#);
    assert_eq!(exchange(&options, "POST", "/v1/publications", true, &bad, "").0, 400);
}

#[test]
fn http_build_registration_requires_auth_and_release_lookup_uses_exact_bindings() {
    let temp = Temp::new();
    let token_file = temp.0.join("token.txt");
    fs::write(&token_file, "0123456789abcdef0123456789abcdef").unwrap();
    let options = Options {
        root: temp.0.join("data"),
        web: None,
        cli_releases: None,
        package: None,
        token_file,
        port: 0,
        public_url: None,
        origin: None,
    };
    Registry::open_with_stage(&options.root, PublicationStage::Stable)
        .unwrap()
        .publish(&app_with_actions(false))
        .unwrap();
    let bindings = "{\"desen\":1,\"package\":\"acme/product\",\"api\":\"https://api.example\",\"actions\":{\"submit\":{\"post\":\"/orders\"}}}";
    let body = Json::Object(vec![
        ("identity".into(), Json::String("acme/product".into())),
        ("engine".into(), Json::String("1.0.0".into())),
        ("bindings".into(), Json::String(bindings.into())),
    ])
    .to_text();
    assert_eq!(exchange(&options, "POST", "/v1/builds", false, body.as_bytes(), "").0, 401);
    let (status, registered) = exchange(&options, "POST", "/v1/builds", true, body.as_bytes(), "");
    assert_eq!(status, 201, "{}", String::from_utf8_lossy(&registered));
    let registered = json::parse_bytes(&registered).unwrap();
    assert!(registered.get("bindings").is_none());
    let query = Json::Object(vec![
        ("identity".into(), Json::String("acme/product".into())),
        ("engine".into(), Json::String("1.0.0".into())),
        ("bindingsHash".into(), registered.get("bindingsHash").unwrap().clone()),
    ])
    .to_text();
    let (status, release) = exchange(&options, "POST", "/v1/releases", false, query.as_bytes(), "");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&release));
    assert_eq!(json::parse_bytes(&release).unwrap().get("version"), Some(&Json::String("1.0.0".into())));
    let changed = query.replace("1.0.0", "1.0.1");
    assert_eq!(exchange(&options, "POST", "/v1/releases", false, changed.as_bytes(), "").0, 404);
}

#[test]
fn an_installed_app_looks_up_metadata_and_fetches_the_immutable_archive() {
    let temp = Temp::new();
    let token_file = temp.0.join("token.txt");
    fs::write(&token_file, "0123456789abcdef0123456789abcdef").unwrap();
    let options = Options {
        root: temp.0.join("data"),
        web: None,
        cli_releases: None,
        package: None,
        token_file,
        port: 0,
        public_url: None,
        origin: None,
    };
    let registry = Registry::open_with_stage(&options.root, PublicationStage::Stable).unwrap();
    let published = registry.publish(&app_with_actions(false)).unwrap();
    let bindings = "{\"desen\":1,\"package\":\"acme/product\",\"api\":\"https://api.example\",\"actions\":{\"submit\":{\"post\":\"/orders\"}}}";
    let registration = registry.register("acme/product", "1.0.0", bindings.as_bytes()).unwrap();
    let query = |archive: Option<Json>| {
        let mut members = vec![
            ("identity".into(), Json::String("acme/product".into())),
            ("engine".into(), Json::String("1.0.0".into())),
            ("bindingsHash".into(), Json::String(registration.bindings_hash.clone())),
        ];
        members.extend(archive.map(|value| ("archive".into(), value)));
        Json::Object(members).to_text()
    };
    let (status, metadata) =
        exchange(&options, "POST", "/v1/releases", false, query(Some(Json::Bool(false))).as_bytes(), "");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&metadata));
    let metadata = json::parse_bytes(&metadata).unwrap();
    assert_eq!(metadata.get("hash"), Some(&Json::String(published.hash.clone())));
    assert_eq!(metadata.get("version"), Some(&Json::String("1.0.0".into())));
    assert!(metadata.get("archive").is_none(), "the metadata alone");
    let (status, inline) = exchange(&options, "POST", "/v1/releases", false, query(None).as_bytes(), "");
    assert_eq!(status, 200);
    assert!(
        json::parse_bytes(&inline).unwrap().get("archive").is_some(),
        "desen pull keeps the archive inline"
    );
    assert_eq!(
        exchange(&options, "POST", "/v1/releases", false, query(Some(Json::Bool(true))).as_bytes(), "").0,
        400
    );
    let (status, bytes) =
        exchange(&options, "GET", "/v1/packages/acme/product/archive?version=1.0.0", false, b"", "");
    assert_eq!(status, 200);
    assert_eq!(bytes, published.archive, "the archive's own bytes");
    assert_eq!(sha256::to_hex(&sha256::sha256(&bytes)), published.hash);
    assert_eq!(exchange(&options, "GET", "/v1/packages/acme/product/archive", false, b"", "").0, 400);
    assert_eq!(
        exchange(&options, "GET", "/v1/packages/acme/product/archive?version=9.9.9", false, b"", "").0,
        404
    );
    // A package named `archive` is still distributed at its own address.
    let named: Files = source(true, &[])
        .into_iter()
        .map(|(path, bytes)| {
            let text =
                String::from_utf8(bytes).unwrap().replace("package acme/product", "package acme/archive");
            (path, text.into_bytes())
        })
        .collect();
    let archive_named = registry.publish(&named).unwrap();
    for target in ["/v1/packages/acme/archive", "/v1/packages/acme/archive?version=1.0.0"] {
        let (status, distributed) = exchange(&options, "GET", target, false, b"", "");
        assert_eq!(status, 200, "{target}: {}", String::from_utf8_lossy(&distributed));
        let distributed = json::parse_bytes(&distributed).unwrap();
        assert_eq!(distributed.get("identity"), Some(&Json::String("acme/archive".into())), "{target}");
        assert_eq!(distributed.get("hash"), Some(&Json::String(archive_named.hash.clone())), "{target}");
    }
    let (status, bytes) =
        exchange(&options, "GET", "/v1/packages/acme/archive/archive?version=1.0.0", false, b"", "");
    assert_eq!(
        (status, bytes),
        (200, archive_named.archive.clone()),
        "the archive of the package named archive"
    );
}

/// An installed app's release check (`desen_shell::update`) against the
/// real registry server: its two requests, the registry's answers and the
/// archive check every shell runs.
#[test]
fn an_installed_build_gets_its_immutable_compatible_release_from_the_real_registry() {
    use desen_shell::update::{Build, Lookup, Platform, Release, check_archive, lookup_answer};

    let temp = Temp::new();
    let token_file = temp.0.join("token.txt");
    fs::write(&token_file, "0123456789abcdef0123456789abcdef").unwrap();
    let options = Options {
        root: temp.0.join("data"),
        web: None,
        cli_releases: None,
        package: None,
        token_file,
        port: 0,
        public_url: None,
        origin: None,
    };
    let registry = Registry::open_with_stage(&options.root, PublicationStage::Stable).unwrap();
    // The request's address: each exchange binds a server of its own.
    const AT: &str = "http://127.0.0.1:1/";
    let send = |request: desen_shell::update::Request| {
        let target = format!("/{}", request.url.strip_prefix(AT).unwrap());
        exchange(&options, if request.post { "POST" } else { "GET" }, &target, false, &request.body, "")
    };
    let look = |build: &Build| -> Release {
        let (status, body) = send(build.lookup());
        match lookup_answer(build, status, &body).unwrap() {
            Lookup::Released(release) => release,
            Lookup::Nothing => panic!("nothing released: {}", String::from_utf8_lossy(&body)),
        }
    };
    let submit = br#"{"desen":1,"package":"acme/product","api":"https://api.example","actions":{"submit":{"post":"/orders"}}}"#;
    let first = registry.publish(&app_with_actions(false)).unwrap();
    let old = Build::new(AT, submit.to_vec(), Platform::Ios).unwrap();
    registry.register("acme/product", old.engine(), submit).unwrap();
    let release = look(&old);
    assert_eq!(
        (release.version.as_str(), release.hash.as_str()),
        (first.version.as_str(), first.hash.as_str())
    );

    // A newer publication between the lookup and the fetch changes nothing
    // about what is fetched: the looked-up version's own bytes.
    let newer = registry.publish(&app_with_actions(false)).unwrap();
    assert_ne!(newer.version, first.version);
    let (status, bytes) = send(old.archive(&release));
    assert_eq!(bytes, first.archive);
    assert_eq!(check_archive(&old, &release, status, &bytes), Ok(()));

    // A publication that needs a binding the old build lacks never reaches
    // it: the old build keeps the newest release its bindings pass.
    let needs_ship = registry.publish(&app_with_actions(true)).unwrap();
    let release = look(&old);
    assert_eq!(release.version, newer.version, "not {}", needs_ship.version);
    let (status, bytes) = send(old.archive(&release));
    assert_eq!(check_archive(&old, &release, status, &bytes), Ok(()));

    // The developer's new build, installed with the new binding, gets it.
    let ship = br#"{"desen":1,"package":"acme/product","api":"https://api.example","actions":{"submit":{"post":"/orders"},"ship":{"post":"/ship"}}}"#;
    let new = Build::new(AT, ship.to_vec(), Platform::Ios).unwrap();
    registry.register("acme/product", new.engine(), ship).unwrap();
    let release = look(&new);
    assert_eq!(release.version, needs_ship.version);
    let (status, bytes) = send(new.archive(&release));
    assert_eq!(check_archive(&new, &release, status, &bytes), Ok(()));
    // Its archive is refused by the old build's own check as well.
    let as_old =
        Release { build_engine: old.engine().into(), bindings_hash: old.bindings_hash().into(), ..release };
    assert!(check_archive(&old, &as_old, status, &bytes).is_err(), "the old bindings lack `ship`");

    // An unregistered build is answered with nothing.
    let other = Build::new(AT, ship.iter().copied().chain(*b" ").collect(), Platform::Ios).unwrap();
    let (status, body) = send(other.lookup());
    assert_eq!(lookup_answer(&other, status, &body), Ok(Lookup::Nothing));
}
