#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use desen_app_server::App;
use desen_core::base::json::{self, Json};
use desen_store::{Files, Store};

const ID: &str = "11111111111111111111111111111111";
const OTHER_ID: &str = "22222222222222222222222222222222";
const EMAIL: &str = "ada@example.test";

struct Fixture {
    path: PathBuf,
    root: PathBuf,
    source: PathBuf,
    account: String,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "desen-adoption-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let root = path.join("accounts");
        let account = App::create_account(&root, EMAIL, "Ada", "fixture password with spaces").unwrap();
        let account = text(&account, "id").to_owned();
        let source = path.join("source");
        fs::create_dir(&source).unwrap();
        let mut store = Store::create_named(&source, "desen.package", &files(b"old"), "First", 123).unwrap();
        let first = store.receipt().id.clone();
        store.write(&first, &files(b"new"), Some("Approved"), 456).unwrap();
        fs::write(source.join("desen.package/.desktop"), b"preserved hidden source metadata").unwrap();
        fs::write(source.join("history/.desktop"), b"preserved hidden history metadata").unwrap();
        Self { path, root, source, account }
    }

    fn account_root(&self) -> PathBuf {
        self.root.join("accounts").join(&self.account)
    }

    fn destination(&self, id: &str) -> PathBuf {
        self.account_root().join("projects").join(id)
    }

    fn metadata(&self, id: &str) -> PathBuf {
        self.account_root().join("metadata").join(format!("{id}.json"))
    }

    fn command(&self, id: &str) -> Command {
        let binary = std::env::var_os("DESEN_ADOPTION_TEST_BINARY")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_desen-app-server")));
        let mut command = Command::new(binary);
        command
            .arg("adopt-project")
            .arg("--root")
            .arg(&self.root)
            .arg("--email")
            .arg(EMAIL)
            .arg("--source")
            .arg(&self.source)
            .arg("--project-id")
            .arg(id)
            .arg("--name")
            .arg("Preserved design");
        command
    }

    fn adopt(&self, id: &str) -> Json {
        success(self.command(id).output().unwrap())
    }

    fn reject(&self, id: &str) {
        let output = self.command(id).output().unwrap();
        assert!(!output.status.success(), "invalid adoption succeeded");
        assert!(!self.destination(id).exists());
        assert!(!self.metadata(id).exists());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn success(output: Output) -> Json {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    json::parse_bytes(&output.stdout).unwrap()
}

fn text<'a>(value: &'a Json, key: &str) -> &'a str {
    match value.get(key).unwrap() {
        Json::String(value) => value,
        _ => unreachable!(),
    }
}

fn files(value: &[u8]) -> Files {
    BTreeMap::from([
        ("package.dsn".into(), b"desen 1\npackage ada/design\n".to_vec()),
        ("pages/home.dsn".into(), value.to_vec()),
        ("assets/data.bin".into(), vec![0, 255, 128]),
    ])
}

fn tree(root: &Path) -> Files {
    let mut pending = vec![PathBuf::new()];
    let mut files = Files::new();
    while let Some(relative) = pending.pop() {
        for entry in fs::read_dir(root.join(&relative)).unwrap() {
            let entry = entry.unwrap();
            let path = relative.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                pending.push(path);
            } else {
                files.insert(path.to_str().unwrap().to_owned(), fs::read(entry.path()).unwrap());
            }
        }
    }
    files
}

#[test]
fn operator_adoption_preserves_every_revision_asset_hidden_file_and_existing_metadata_bytes() {
    let fixture = Fixture::new();
    let before = tree(&fixture.source);
    let metadata = fixture.path.join("metadata.json");
    fs::write(&metadata, br#"{"targets":{"web":true,"macos_app":true,"macos_package":false,"ios":false}}"#)
        .unwrap();
    let mut command = fixture.command(ID);
    command.arg("--metadata").arg(&metadata);
    let receipt = success(command.output().unwrap());
    assert_eq!(text(&receipt, "id"), ID);
    assert_eq!(text(&receipt, "account"), fixture.account);
    assert_eq!(text(&receipt, "revision"), "r0000000000000002");
    assert_eq!(tree(&fixture.source), before, "source was modified");
    assert_eq!(tree(&fixture.destination(ID)), before);
    let store = Store::open(fixture.destination(ID)).unwrap();
    assert_eq!(store.read(Some("r0000000000000001")).unwrap(), files(b"old"));
    assert_eq!(store.read(None).unwrap(), files(b"new"));
    let history = store.history().unwrap();
    assert_eq!(history[0].time_ms, 456);
    assert_eq!(history[0].label.as_deref(), Some("Approved"));
    assert_eq!(history[1].time_ms, 123);
    assert_eq!(history[1].label.as_deref(), Some("First"));

    let preserved = br#"{ "targets": {"ios": false,"web":true,"macos_package":false,"macos_app":true}, "name": "Preserved design" }"#;
    fs::write(fixture.metadata(ID), preserved).unwrap();
    let mut command = fixture.command(ID);
    command.arg("--metadata").arg(&metadata);
    assert_eq!(success(command.output().unwrap()), receipt);
    assert_eq!(fs::read(fixture.metadata(ID)).unwrap(), preserved);
    assert_eq!(fs::read_dir(fixture.account_root().join("metadata")).unwrap().count(), 1);
    assert_eq!(fs::read_dir(fixture.account_root().join("projects")).unwrap().count(), 1);
    let provenance = fixture.account_root().join("adoptions").join(format!("{ID}.json"));
    assert_eq!(json::parse_bytes(&fs::read(provenance).unwrap()).unwrap(), *receipt.get("adoption").unwrap());
}

#[test]
fn operator_adoption_rejects_conflicts_without_replacing_the_existing_project() {
    let fixture = Fixture::new();
    fixture.adopt(ID);
    let before = tree(&fixture.account_root());
    let mut store = Store::open(&fixture.source).unwrap();
    let expected = store.receipt().id.clone();
    store.write(&expected, &files(b"different"), None, 789).unwrap();
    let output = fixture.command(ID).output().unwrap();
    assert!(!output.status.success());
    assert_eq!(tree(&fixture.account_root()), before);
    assert_eq!(Store::open(fixture.destination(ID)).unwrap().read(None).unwrap(), files(b"new"));
}

#[test]
fn operator_adoption_can_finish_after_store_visibility_before_metadata_visibility() {
    let fixture = Fixture::new();
    let first = fixture.adopt(ID);
    let metadata = fs::read(fixture.metadata(ID)).unwrap();
    fs::remove_file(fixture.metadata(ID)).unwrap();
    let before = tree(&fixture.destination(ID));
    assert_eq!(fixture.adopt(ID), first);
    assert_eq!(fs::read(fixture.metadata(ID)).unwrap(), metadata);
    assert_eq!(tree(&fixture.destination(ID)), before);
    assert_eq!(fs::read_dir(fixture.account_root().join("projects")).unwrap().count(), 1);
}

#[test]
fn operator_adoption_refuses_dirty_mirrors_old_corruption_unknown_history_and_file_limits() {
    for invalid in [
        "dirty",
        "old-object",
        "history-file",
        "empty-source-folder",
        "large-file",
        "pending-create",
        "old-oversized-snapshot",
    ] {
        let fixture = Fixture::new();
        fixture.adopt(ID);
        match invalid {
            "dirty" => fs::write(fixture.source.join("desen.package/pages/home.dsn"), b"unsaved").unwrap(),
            "old-object" => {
                let store = Store::open(&fixture.source).unwrap();
                let history = store.history().unwrap();
                let hash = &history[1].files["pages/home.dsn"];
                fs::write(fixture.source.join("history/objects").join(hash), b"corrupt").unwrap();
            }
            "history-file" => fs::write(fixture.source.join("history/unexpected.txt"), b"unowned").unwrap(),
            "empty-source-folder" => fs::create_dir(fixture.source.join("desen.package/unowned")).unwrap(),
            "large-file" => {
                fs::File::create(fixture.source.join("desen.package/large.bin"))
                    .unwrap()
                    .set_len(desen_store::MAX_FILE_BYTES as u64 + 1)
                    .unwrap();
            }
            "pending-create" => {
                fs::write(fixture.source.join("pending-create.json"), b"unfinished").unwrap();
            }
            "old-oversized-snapshot" => {
                let mut store = Store::open(&fixture.source).unwrap();
                let mut oversized = files(b"large");
                oversized.insert("assets/large.bin".into(), vec![0; 13 * 1024 * 1024]);
                let expected = store.receipt().id.clone();
                let revision = store.write(&expected, &oversized, None, 789).unwrap();
                store.write(&revision.id, &files(b"small again"), None, 790).unwrap();
            }
            _ => unreachable!(),
        }
        let before = tree(&fixture.source);
        fixture.reject(OTHER_ID);
        assert_eq!(tree(&fixture.source), before, "{invalid} source was changed");
        assert_eq!(fs::read_dir(fixture.account_root().join("projects")).unwrap().count(), 1);
    }
}

#[test]
fn operator_adoption_requires_an_existing_account_and_valid_deployment_metadata() {
    let fixture = Fixture::new();
    fixture.adopt(ID);
    let before = tree(&fixture.account_root());
    let metadata = fixture.path.join("metadata.json");
    for invalid in [
        r#"{"adoption":{"source_sha256":"forged"}}"#,
        r#"{"name":"Different name"}"#,
        r#"{"name":"Preserved design","name":"Preserved design"}"#,
        r#"{"targets":{"web":true}}"#,
    ] {
        fs::write(&metadata, invalid).unwrap();
        let output = fixture.command(OTHER_ID).arg("--metadata").arg(&metadata).output().unwrap();
        assert!(!output.status.success(), "{invalid}");
        assert!(!fixture.metadata(OTHER_ID).exists());
    }
    let command = fixture.command(OTHER_ID);
    // Rebuild rather than overriding the same option: duplicate options also fail.
    let args = command.get_args().map(|value| value.to_owned()).collect::<Vec<_>>();
    let at = args.iter().position(|value| value == EMAIL).unwrap();
    let mut missing_args = args;
    missing_args[at] = "missing@example.test".into();
    let output = Command::new(command.get_program()).args(missing_args).output().unwrap();
    assert!(!output.status.success());
    assert_eq!(tree(&fixture.account_root()), before);
}

#[cfg(unix)]
#[test]
fn operator_adoption_refuses_source_and_destination_symlinks() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    fixture.adopt(ID);
    let external = fixture.path.join("external");
    fs::write(&external, b"outside").unwrap();
    let alias = fixture.source.join("desen.package/alias");
    symlink(&external, &alias).unwrap();
    fixture.reject(OTHER_ID);
    assert_eq!(fs::read(&external).unwrap(), b"outside");
    fs::remove_file(alias).unwrap();
    symlink(fixture.destination(ID), fixture.destination(OTHER_ID)).unwrap();
    assert!(!fixture.command(OTHER_ID).output().unwrap().status.success());
    assert!(!fixture.metadata(OTHER_ID).exists());
    fs::remove_file(fixture.destination(OTHER_ID)).unwrap();
    let actual = fixture.path.join("actual-source");
    fs::rename(&fixture.source, &actual).unwrap();
    symlink(actual, &fixture.source).unwrap();
    fixture.reject(OTHER_ID);
}
