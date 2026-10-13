#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use desen_cli::distribution::{self, Options, Request, Response, Transport};
use desen_core::base::{
    archive::{Archive, Entry},
    base64,
    json::{self, Json},
    sha256::{sha256, to_hex},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "desen-native-distribution-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const MANIFEST: &str =
    "desen 1\n\npackage acme/store\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const PAGE: &str = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n";
const CONTRACT: &str = "action submit(order: text): none\n";
const BINDINGS: &str = "{ \"desen\": 1, \"package\": \"acme/store\", \"api\": \"https://api.example\", \"actions\": { \"submit\": { \"post\": \"/orders\" } } }\n";

fn entries(version: &str) -> Vec<Entry> {
    vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.replace("1.0.0", version).into_bytes() },
        Entry { path: "pages/home.dsn".into(), bytes: PAGE.as_bytes().to_vec() },
        Entry { path: "contract.dsn".into(), bytes: CONTRACT.as_bytes().to_vec() },
    ]
}

fn publication(version: &str) -> Json {
    with_entries(version, entries(version))
}

fn with_entries(version: &str, entries: Vec<Entry>) -> Json {
    let archive = Archive::from_entries(entries).unwrap();
    let bytes = archive.to_bytes();
    Json::Object(vec![
        ("identity".into(), Json::String("acme/store".into())),
        ("version".into(), Json::String(version.into())),
        ("engine".into(), Json::String("1.0".into())),
        ("hash".into(), Json::String(to_hex(&sha256(&bytes)))),
        ("archive".into(), Json::Object(vec![("data".into(), Json::String(base64::encode(&bytes)))])),
    ])
}

fn set(value: &mut Json, name: &str, new: Json) {
    if let Json::Object(fields) = value {
        fields.iter_mut().find(|(key, _)| key == name).unwrap().1 = new;
    }
}

fn response(value: Json) -> Response {
    Response { status: 200, body: value.to_text().into_bytes() }
}

struct Registry<F>(F);

impl<F: FnMut(&Request) -> Result<Response, String>> Transport for Registry<F> {
    fn send(&mut self, request: &Request) -> Result<Response, String> {
        self.0(request)
    }
}

fn options(identity: Option<&str>) -> Options {
    Options {
        identity: identity.map(str::to_string),
        registry: Some("http://127.0.0.1:8000/distribution/".into()),
        ..Options::default()
    }
}

fn first(root: &Path) {
    let mut registry = Registry(|request: &Request| {
        assert_eq!(request.url, "http://127.0.0.1:8000/distribution/v1/packages/acme/store");
        assert!(request.body.is_none());
        assert!(request.token.is_none());
        Ok(response(publication("1.0.0")))
    });
    let output =
        distribution::run_with_transport("pull", &options(Some("acme/store")), root, None, &mut registry)
            .unwrap();
    assert_eq!(output, "acme/store@1.0.0 → desen.package\n");
}

fn released(root: &Path, latest: Json) -> Result<String, distribution::Error> {
    let mut registry = Registry(|request: &Request| {
        if request.url.ends_with("?version=1.0.0") {
            assert!(request.body.is_none());
            Ok(response(publication("1.0.0")))
        } else {
            assert!(request.url.ends_with("/v1/releases"));
            let body = json::parse(request.body.as_deref().unwrap()).unwrap();
            assert_eq!(body.get("identity"), Some(&Json::String("acme/store".into())));
            assert_eq!(body.get("engine"), Some(&Json::String("1.0.0".into())));
            assert_eq!(body.get("bindingsHash"), Some(&Json::String(to_hex(&sha256(BINDINGS.as_bytes())))));
            Ok(response(latest.clone()))
        }
    });
    distribution::run_with_transport("pull", &options(None), root, None, &mut registry)
}

#[test]
fn native_first_pull_uses_real_core_verification_and_adjacent_empty_bindings() {
    let root = Scratch::new();
    first(root.path());
    assert_eq!(fs::read_to_string(root.path().join("desen.package/package.dsn")).unwrap(), MANIFEST);
    let text = fs::read_to_string(root.path().join("bindings.json")).unwrap();
    let bindings = json::parse(&text).unwrap();
    assert_eq!(bindings.get("package"), Some(&Json::String("acme/store".into())));
    assert_eq!(bindings.get("api"), Some(&Json::String(String::new())));
    assert_eq!(
        bindings.get("actions").unwrap().get("submit").unwrap().get("post"),
        Some(&Json::String(String::new()))
    );
    assert!(text.ends_with('\n'));
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}

#[test]
fn native_binding_skeleton_retains_pagination_streams_and_error_requirements() {
    let root = Scratch::new();
    let mut files = entries("1.0.0");
    files[2].bytes = b"data items(): list<text>\n  paginated: true\n\naction watch(): stream<text>\n  errors: [unavailable]\n".to_vec();
    let published = with_entries("1.0.0", files);
    let mut registry = Registry(|_: &Request| Ok(response(published.clone())));
    distribution::run_with_transport("pull", &options(Some("acme/store")), root.path(), None, &mut registry)
        .unwrap();
    let bindings = json::parse(&fs::read_to_string(root.path().join("bindings.json")).unwrap()).unwrap();
    let data = bindings.get("data").unwrap().get("items").unwrap();
    assert_eq!(data.get("get"), Some(&Json::String(String::new())));
    assert_eq!(data.get("page").unwrap().get("kind"), Some(&Json::String(String::new())));
    assert_eq!(data.get("page").unwrap().get("param"), Some(&Json::String(String::new())));
    let action = bindings.get("actions").unwrap().get("watch").unwrap();
    assert_eq!(action.get("post"), Some(&Json::String(String::new())));
    assert_eq!(action.get("stream"), Some(&Json::String(String::new())));
    assert_eq!(action.get("errors").unwrap().get("unavailable"), Some(&Json::Array(Vec::new())));
}

#[test]
fn native_register_does_not_fall_back_to_legacy_bindings_when_sources_are_ambiguous() {
    let root = Scratch::new();
    for name in ["first", "second"] {
        fs::create_dir_all(root.path().join(format!("desen/acme/{name}/desen.package"))).unwrap();
    }
    fs::write(root.path().join("desen/bindings.json"), BINDINGS).unwrap();
    let mut registry =
        Registry(|_: &Request| -> Result<Response, String> { panic!("ambiguous package reached registry") });
    assert!(
        distribution::run_with_transport(
            "register",
            &options(None),
            root.path(),
            Some("token"),
            &mut registry
        )
        .unwrap_err()
        .to_string()
        .contains("--package")
    );
    fs::remove_dir_all(root.path().join("desen")).unwrap();
    fs::write(root.path().join("desen"), "not a directory").unwrap();
    assert!(
        distribution::run_with_transport(
            "register",
            &options(None),
            root.path(),
            Some("token"),
            &mut registry
        )
        .is_err()
    );
}

#[test]
fn native_registry_arguments_accept_any_order_and_reject_duplicates() {
    let args = [
        "--bindings",
        "config/bindings.json",
        "--registry",
        "https://registry.example/",
        "acme/store",
        "--package",
        "sources/desen.package",
    ]
    .map(str::to_string);
    let parsed = distribution::parse_args("pull", &args).unwrap();
    assert_eq!(parsed.identity.as_deref(), Some("acme/store"));
    assert_eq!(parsed.package.as_deref(), Some(Path::new("sources/desen.package")));
    assert_eq!(parsed.bindings.as_deref(), Some(Path::new("config/bindings.json")));
    for args in [
        vec!["--registry"],
        vec!["--registry", "https://one.example", "--registry", "https://two.example"],
        vec!["--bindings", "--registry"],
        vec!["acme/store", "other/store"],
    ] {
        assert!(
            distribution::parse_args("pull", &args.into_iter().map(str::to_string).collect::<Vec<_>>())
                .is_err()
        );
    }
    assert!(distribution::parse_args("register", &["acme/store".into()]).is_err());
}

#[test]
fn native_distribution_usage_and_registry_failures_have_distinct_exit_codes() {
    let root = Scratch::new();
    let mut registry = Registry(|_: &Request| Err("network failure".into()));
    let missing = distribution::run_with_transport("pull", &options(None), root.path(), None, &mut registry)
        .unwrap_err();
    assert_eq!(missing.exit_code(), 2);
    let network = distribution::run_with_transport(
        "pull",
        &options(Some("acme/store")),
        root.path(),
        None,
        &mut registry,
    )
    .unwrap_err();
    assert_eq!(network.exit_code(), 1);
    for name in ["first", "second"] {
        fs::create_dir_all(root.path().join(format!("desen/acme/{name}/desen.package"))).unwrap();
    }
    let ambiguous = distribution::run_with_transport(
        "register",
        &options(None),
        root.path(),
        Some("token"),
        &mut registry,
    )
    .unwrap_err();
    assert_eq!(ambiguous.exit_code(), 2);
}

#[test]
fn native_commands_work_without_a_node_or_npm_host() {
    let root = Scratch::new();
    let pull = Command::new(env!("CARGO_BIN_EXE_desen"))
        .env_clear()
        .env("PATH", "/nonexistent")
        .current_dir(root.path())
        .args(["pull", "acme/store", "--registry", "http://registry.example/"])
        .output()
        .unwrap();
    assert_eq!(pull.status.code(), Some(2));
    assert!(String::from_utf8(pull.stderr).unwrap().contains("registry must use HTTPS or loopback HTTP"));
    let register = Command::new(env!("CARGO_BIN_EXE_desen"))
        .env_clear()
        .env("PATH", "/nonexistent")
        .current_dir(root.path())
        .args(["register", "--registry", "http://127.0.0.1:8000/"])
        .output()
        .unwrap();
    assert_eq!(register.status.code(), Some(2));
    assert!(String::from_utf8(register.stderr).unwrap().contains("DESEN_REGISTRY_TOKEN"));
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn native_pull_rejects_unsafe_registry_metadata_and_paths_without_writing() {
    let root = Scratch::new();
    for registry in [
        "http://registry.example/",
        "https://user:secret@registry.example/",
        "https://registry.example/?token=x",
        "https://registry.example/#x",
        "https://registry.example\\@127.0.0.1/",
    ] {
        let mut choices = options(Some("acme/store"));
        choices.registry = Some(registry.into());
        let mut transport =
            Registry(|_: &Request| -> Result<Response, String> { panic!("unsafe URL reached transport") });
        assert!(
            distribution::run_with_transport("pull", &choices, root.path(), None, &mut transport).is_err()
        );
    }
    let mut hash = publication("1.0.0");
    set(&mut hash, "hash", Json::String("0".repeat(64)));
    let mut version = publication("1.0.0");
    set(&mut version, "version", Json::String("2.0.0".into()));
    let mut identity = publication("1.0.0");
    set(&mut identity, "identity", Json::String("other/store".into()));
    let mut invalid = entries("1.0.0");
    invalid[0].bytes = b"not a Desen package\n".to_vec();
    let mut collision = entries("1.0.0");
    collision.push(Entry { path: "pages".into(), bytes: Vec::new() });
    let mut unsafe_path = entries("1.0.0");
    unsafe_path.push(Entry { path: "C:\\outside".into(), bytes: Vec::new() });
    for publication in [
        hash,
        version,
        identity,
        with_entries("1.0.0", invalid),
        with_entries("1.0.0", collision),
        with_entries("1.0.0", unsafe_path),
    ] {
        let mut transport = Registry(|_: &Request| Ok(response(publication.clone())));
        assert!(
            distribution::run_with_transport(
                "pull",
                &options(Some("acme/store")),
                root.path(),
                None,
                &mut transport
            )
            .is_err()
        );
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }
}

#[test]
fn native_registered_pull_updates_source_and_preserves_exact_developer_bindings() {
    let root = Scratch::new();
    first(root.path());
    fs::write(root.path().join("bindings.json"), BINDINGS).unwrap();
    let mut entries = entries("1.0.1");
    entries[1].bytes = PAGE.replace("320", "360").into_bytes();
    let output = released(root.path(), with_entries("1.0.1", entries)).unwrap();
    assert_eq!(output, "acme/store@1.0.1 → desen.package\n");
    assert_eq!(
        fs::read_to_string(root.path().join("desen.package/pages/home.dsn")).unwrap(),
        PAGE.replace("320", "360")
    );
    assert_eq!(fs::read_to_string(root.path().join("bindings.json")).unwrap(), BINDINGS);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}

#[test]
fn native_pull_preserves_local_edits_and_hidden_files() {
    let root = Scratch::new();
    first(root.path());
    fs::write(root.path().join("bindings.json"), BINDINGS).unwrap();
    let page = root.path().join("desen.package/pages/home.dsn");
    fs::write(&page, PAGE.replace("320", "360")).unwrap();
    assert!(
        released(root.path(), publication("1.0.1"))
            .unwrap_err()
            .to_string()
            .contains("local package changes are preserved")
    );
    assert_eq!(fs::read_to_string(&page).unwrap(), PAGE.replace("320", "360"));
    fs::write(&page, PAGE).unwrap();
    fs::write(root.path().join("desen.package/.developer"), "keep").unwrap();
    assert!(
        released(root.path(), publication("1.0.1"))
            .unwrap_err()
            .to_string()
            .contains("hidden package files are preserved")
    );
    assert_eq!(fs::read_to_string(root.path().join("desen.package/.developer")).unwrap(), "keep");
}

#[test]
fn native_pull_preserves_source_when_bindings_change_during_download_or_deploy_fails() {
    let root = Scratch::new();
    first(root.path());
    let binding = root.path().join("bindings.json");
    fs::write(&binding, BINDINGS).unwrap();
    let changed = BINDINGS.replace("api.example", "changed.example");
    let mut registry = Registry(|request: &Request| {
        if request.url.contains("?version=") {
            Ok(response(publication("1.0.0")))
        } else {
            fs::write(&binding, &changed).unwrap();
            Ok(response(publication("1.0.1")))
        }
    });
    let error = distribution::run_with_transport("pull", &options(None), root.path(), None, &mut registry)
        .unwrap_err()
        .to_string();
    assert!(error.contains("bindings changed during pull"), "{error}");
    assert_eq!(fs::read_to_string(&binding).unwrap(), changed);
    assert_eq!(fs::read_to_string(root.path().join("desen.package/package.dsn")).unwrap(), MANIFEST);
    fs::write(&binding, BINDINGS).unwrap();
    let mut files = entries("1.0.1");
    files[2].bytes = "action submit(order: text): none\n\naction cancel(): none\n".as_bytes().to_vec();
    files[1].bytes = PAGE
        .replace(
            "  structure.screen: true",
            "  interaction.pointer.click: invoke cancel()\n  structure.screen: true",
        )
        .into_bytes();
    assert!(
        released(root.path(), with_entries("1.0.1", files))
            .unwrap_err()
            .to_string()
            .contains("local deploy check")
    );
    assert_eq!(fs::read_to_string(root.path().join("desen.package/package.dsn")).unwrap(), MANIFEST);
}

#[test]
fn native_register_sends_exact_authorized_bindings_and_verifies_the_receipt() {
    let root = Scratch::new();
    first(root.path());
    let binding = root.path().join("bindings.json");
    fs::write(&binding, BINDINGS).unwrap();
    let mut registry = Registry(|request: &Request| {
        assert_eq!(request.url, "http://127.0.0.1:8000/distribution/v1/builds");
        assert_eq!(request.token.as_deref(), Some("build-token"));
        let body = json::parse(request.body.as_deref().unwrap()).unwrap();
        assert_eq!(body.get("bindings"), Some(&Json::String(BINDINGS.into())));
        Ok(response(Json::Object(vec![
            ("identity".into(), Json::String("acme/store".into())),
            ("engine".into(), Json::String("1.0.0".into())),
            ("bindingsHash".into(), Json::String(to_hex(&sha256(BINDINGS.as_bytes())))),
        ])))
    });
    assert_eq!(
        distribution::run_with_transport(
            "register",
            &options(None),
            root.path(),
            Some("build-token"),
            &mut registry
        )
        .unwrap(),
        "acme/store registered for engine 1.0.0\n"
    );
    for token in [None, Some(""), Some("has space"), Some("line\nbreak")] {
        assert!(
            distribution::run_with_transport("register", &options(None), root.path(), token, &mut registry)
                .unwrap_err()
                .to_string()
                .contains("DESEN_REGISTRY_TOKEN")
        );
    }
    let mut bad = Registry(|_: &Request| {
        Ok(response(Json::Object(vec![
            ("identity".into(), Json::String("acme/store".into())),
            ("engine".into(), Json::String("1.0.0".into())),
            ("bindingsHash".into(), Json::String("0".repeat(64))),
        ])))
    });
    assert!(
        distribution::run_with_transport(
            "register",
            &options(None),
            root.path(),
            Some("build-token"),
            &mut bad
        )
        .unwrap_err()
        .to_string()
        .contains("registration metadata")
    );
    fs::write(&binding, format!("\u{feff}{BINDINGS}")).unwrap();
    assert!(
        distribution::run_with_transport(
            "register",
            &options(None),
            root.path(),
            Some("build-token"),
            &mut registry
        )
        .is_err()
    );
}

#[test]
fn native_pull_keeps_explicit_targets_and_both_previous_layouts_in_place() {
    for target in ["designs/desen.package", "desen/acme/store/desen.package", "desen/store.desen"] {
        let root = Scratch::new();
        let mut choices = options(Some("acme/store"));
        choices.package = Some(target.into());
        let mut registry = Registry(|_: &Request| Ok(response(publication("1.0.0"))));
        distribution::run_with_transport("pull", &choices, root.path(), None, &mut registry).unwrap();
        let source = root.path().join(target);
        let binding = source.parent().unwrap().join("bindings.json");
        fs::write(&binding, BINDINGS).unwrap();
        let mut update = options(None);
        if target == "designs/desen.package" {
            update.package = Some(target.into());
        }
        let mut registry = Registry(|request: &Request| {
            Ok(response(if request.url.contains("?version=") {
                publication("1.0.0")
            } else {
                publication("1.0.1")
            }))
        });
        distribution::run_with_transport("pull", &update, root.path(), None, &mut registry).unwrap();
        assert!(fs::read_to_string(source.join("package.dsn")).unwrap().contains("1.0.1"));
        assert_eq!(fs::read_to_string(binding).unwrap(), BINDINGS);
        if target != "desen.package" {
            assert!(!root.path().join("desen.package").exists());
        }
    }
}

#[test]
fn native_pull_rejects_other_identities_ambiguous_sources_and_binding_paths_inside_source() {
    let root = Scratch::new();
    first(root.path());
    let mut untouched =
        Registry(|_: &Request| -> Result<Response, String> { panic!("unsafe selection reached registry") });
    assert!(
        distribution::run_with_transport(
            "pull",
            &options(Some("other/store")),
            root.path(),
            None,
            &mut untouched
        )
        .unwrap_err()
        .to_string()
        .contains("different package identity")
    );
    let source = root.path().join("desen/store.desen");
    fs::create_dir_all(&source).unwrap();
    for file in entries("1.0.0") {
        let target = source.join(file.path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, file.bytes).unwrap();
    }
    assert!(
        distribution::run_with_transport(
            "pull",
            &options(Some("acme/store")),
            root.path(),
            None,
            &mut untouched
        )
        .unwrap_err()
        .to_string()
        .contains("ambiguous")
    );
    let separate = Scratch::new();
    let mut choices = options(Some("acme/store"));
    choices.bindings = Some("desen.package/bindings.json".into());
    assert!(
        distribution::run_with_transport("pull", &choices, separate.path(), None, &mut untouched)
            .unwrap_err()
            .to_string()
            .contains("outside the published package")
    );
    assert_eq!(fs::read_dir(separate.path()).unwrap().count(), 0);
}

#[test]
fn native_first_pull_preserves_files_claimed_while_the_archive_downloads() {
    for claim_binding in [true, false] {
        let root = Scratch::new();
        let mut registry = Registry(|_: &Request| {
            if claim_binding {
                fs::write(root.path().join("bindings.json"), "developer bindings").unwrap();
            } else {
                fs::create_dir(root.path().join("desen.package")).unwrap();
            }
            Ok(response(publication("1.0.0")))
        });
        assert!(
            distribution::run_with_transport(
                "pull",
                &options(Some("acme/store")),
                root.path(),
                None,
                &mut registry
            )
            .is_err()
        );
        if claim_binding {
            assert_eq!(fs::read_to_string(root.path().join("bindings.json")).unwrap(), "developer bindings");
            assert!(!root.path().join("desen.package").exists());
        } else {
            assert_eq!(fs::read_dir(root.path().join("desen.package")).unwrap().count(), 0);
            assert!(!root.path().join("bindings.json").exists());
        }
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}

#[cfg(unix)]
#[test]
fn native_bindings_and_source_symbolic_links_are_never_followed() {
    let root = Scratch::new();
    first(root.path());
    let original = root.path().join("bindings.json");
    let outside = root.path().join("outside.json");
    fs::rename(&original, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &original).unwrap();
    let mut registry =
        Registry(|_: &Request| -> Result<Response, String> { panic!("symbolic links reached registry") });
    assert!(
        distribution::run_with_transport(
            "register",
            &options(None),
            root.path(),
            Some("token"),
            &mut registry
        )
        .is_err()
    );
    assert!(
        distribution::run_with_transport("pull", &options(None), root.path(), None, &mut registry).is_err()
    );
    fs::remove_file(&original).unwrap();
    fs::rename(&outside, &original).unwrap();
    let source = root.path().join("desen.package");
    let backup = root.path().join("outside.package");
    fs::rename(&source, &backup).unwrap();
    std::os::unix::fs::symlink(&backup, &source).unwrap();
    assert!(
        distribution::run_with_transport("pull", &options(None), root.path(), None, &mut registry).is_err()
    );
    assert_eq!(fs::read_to_string(backup.join("package.dsn")).unwrap(), MANIFEST);
}
