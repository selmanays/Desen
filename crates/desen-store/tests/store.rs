#![cfg(any(target_vendor = "apple", target_os = "linux"))]
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use desen_store::{Error, Files, Index, Revision, Store};

// The same regression can run against the previous Store API: its fallback is
// exactly the old service's bounded export followed by stored ZIP encoding.
#[allow(dead_code)]
trait LegacyZipExport {
    fn export_zip_limited(&self, max_bytes: usize, max_entries: usize) -> Result<Vec<u8>, Error>;
}

impl LegacyZipExport for Store {
    fn export_zip_limited(&self, max_bytes: usize, max_entries: usize) -> Result<Vec<u8>, Error> {
        let files = self.export_limited(max_bytes, max_entries)?;
        desen_store::zip_limited(&files, max_bytes)
    }
}

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "desen-store-{}-{}",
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

fn files(items: &[(&str, &[u8])]) -> Files {
    items.iter().map(|(path, bytes)| ((*path).into(), bytes.to_vec())).collect()
}

#[test]
fn reopen_preserves_bytes_and_history_outside_the_working_folder() {
    let temp = Temp::new();
    let first = files(&[("manifest.txt", b"one"), ("assets/pixel.bin", &[0, 255, 0])]);
    let mut store = Store::create(&temp.0, "document", &first, 123).unwrap();
    let second = files(&[("manifest.txt", b"two"), ("assets/pixel.bin", &[0, 255, 0])]);
    let head = store.write("r0000000000000001", &second, None, 456).unwrap();
    assert_eq!(head.id, "r0000000000000002");
    assert_eq!(head.parent.as_deref(), Some("r0000000000000001"));
    drop(store);
    let reopened = Store::open(&temp.0).unwrap();
    assert_eq!(reopened.read(None).unwrap(), second);
    assert_eq!(reopened.read(Some("r0000000000000001")).unwrap(), first);
    assert_eq!(reopened.receipt().time_ms, 456);
    assert_eq!(fs::read(temp.0.join("document/assets/pixel.bin")).unwrap(), [0, 255, 0]);
    assert!(temp.0.join("history/index.json").is_file());
    assert!(!temp.0.join("document/history").exists());
}

#[test]
fn unchanged_objects_are_shared_and_named_points_do_not_duplicate_bytes() {
    let temp = Temp::new();
    let snapshot = files(&[("a.txt", b"unchanged"), ("b.txt", b"unchanged")]);
    let mut store = Store::create(&temp.0, "document", &snapshot, 10).unwrap();
    assert_eq!(fs::read_dir(temp.0.join("history/objects")).unwrap().count(), 1);
    let unchanged = store.write("r0000000000000001", &snapshot, None, 20).unwrap();
    assert_eq!(unchanged.id, "r0000000000000001");
    let named = store.write(&unchanged.id, &snapshot, Some("Approved copy"), 30).unwrap();
    assert_eq!(named.id, "r0000000000000002");
    assert_eq!(named.label.as_deref(), Some("Approved copy"));
    assert_eq!(fs::read_dir(temp.0.join("history/objects")).unwrap().count(), 1);
    assert_eq!(store.history().unwrap().len(), 2);
}

#[test]
fn optimistic_base_checks_also_apply_to_unchanged_writes() {
    let temp = Temp::new();
    let snapshot = files(&[("a.txt", b"one")]);
    let mut first = Store::create(&temp.0, "document", &snapshot, 10).unwrap();
    let mut second = Store::open(&temp.0).unwrap();
    let newer = first.write("r0000000000000001", &snapshot, Some("point"), 20).unwrap();
    assert!(matches!(second.write("r0000000000000001", &snapshot, None, 30), Err(Error::Conflict { .. })));
    assert_eq!(second.write(&newer.id, &snapshot, None, 40).unwrap().id, newer.id);
}

#[test]
fn restoring_an_old_snapshot_creates_a_new_revision_and_keeps_later_history() {
    let temp = Temp::new();
    let original = files(&[("a.txt", b"old")]);
    let mut store = Store::create(&temp.0, "document", &original, 10).unwrap();
    let changed = files(&[("a.txt", b"new")]);
    store.write("r0000000000000001", &changed, None, 20).unwrap();
    let old = store.read(Some("r0000000000000001")).unwrap();
    store.write("r0000000000000002", &old, Some("Restored"), 30).unwrap();
    assert_eq!(
        store.history().unwrap().iter().map(|revision| revision.id.clone()).collect::<Vec<_>>(),
        ["r0000000000000003", "r0000000000000002", "r0000000000000001"]
    );
    assert_eq!(store.read(None).unwrap(), original);
    assert_eq!(store.read(Some("r0000000000000002")).unwrap(), changed);
}

#[test]
fn corrupt_objects_are_rejected_without_overwriting_the_working_tree() {
    let temp = Temp::new();
    let snapshot = files(&[("a.txt", b"good")]);
    let store = Store::create(&temp.0, "document", &snapshot, 10).unwrap();
    let hash = store.receipt().files["a.txt"].clone();
    fs::write(temp.0.join("history/objects").join(hash), b"corrupt").unwrap();
    assert!(matches!(store.read(None), Err(Error::Corrupt(_))));
    assert!(matches!(Store::open(&temp.0), Err(Error::Corrupt(_))));
    assert_eq!(fs::read(temp.0.join("document/a.txt")).unwrap(), b"good");
}

#[test]
fn unsafe_paths_and_file_directory_collisions_are_rejected_before_creating_history() {
    for path in ["../outside", "/absolute", "a//b", "a/./b", "a/../b", "a\\b"] {
        let temp = Temp::new();
        assert!(matches!(
            Store::create(&temp.0, "document", &files(&[(path, b"bad")]), 10),
            Err(Error::Invalid(_))
        ));
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    }
    let temp = Temp::new();
    assert!(matches!(
        Store::create(&temp.0, "document", &files(&[("a", b"one"), ("a/b", b"two")]), 10),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(Store::create(&temp.0, "history", &Files::new(), 10), Err(Error::Invalid(_))));
}

#[test]
fn new_stores_never_overwrite_an_existing_destination() {
    let temp = Temp::new();
    fs::write(temp.0.join("precious.txt"), b"keep").unwrap();
    assert!(matches!(Store::create(&temp.0, "document", &Files::new(), 10), Err(Error::NonEmpty)));
    assert_eq!(fs::read(temp.0.join("precious.txt")).unwrap(), b"keep");
    assert!(!temp.0.join("history").exists());
}

#[test]
fn symlinks_cannot_redirect_history_or_working_files() {
    use std::os::unix::fs::symlink;
    let temp = Temp::new();
    let outside = Temp::new();
    let snapshot = files(&[("a.txt", b"keep")]);
    let mut store = Store::create(&temp.0, "document", &snapshot, 10).unwrap();
    fs::remove_file(temp.0.join("document/a.txt")).unwrap();
    fs::write(outside.0.join("target.txt"), b"outside").unwrap();
    symlink(outside.0.join("target.txt"), temp.0.join("document/a.txt")).unwrap();
    assert!(store.write("r0000000000000001", &files(&[("a.txt", b"replace")]), None, 20).is_err());
    assert_eq!(fs::read(outside.0.join("target.txt")).unwrap(), b"outside");
    fs::remove_file(temp.0.join("document/a.txt")).unwrap();
    fs::write(temp.0.join("document/a.txt"), b"keep").unwrap();
    fs::rename(temp.0.join("history/objects"), temp.0.join("old-objects")).unwrap();
    symlink(&outside.0, temp.0.join("history/objects")).unwrap();
    assert!(Store::open(&temp.0).is_err());
    assert_eq!(fs::read(outside.0.join("target.txt")).unwrap(), b"outside");
}

#[test]
fn deletion_updates_the_mirror_but_keeps_prior_bytes_and_preserves_unowned_files() {
    let temp = Temp::new();
    let original = files(&[("keep.txt", b"keep"), ("sub/remove.txt", b"remove")]);
    let mut store = Store::create(&temp.0, "document", &original, 10).unwrap();
    let changed = files(&[("keep.txt", b"keep")]);
    store.write("r0000000000000001", &changed, None, 20).unwrap();
    assert!(!temp.0.join("document/sub").exists());
    assert_eq!(store.read(Some("r0000000000000001")).unwrap(), original);
    fs::write(temp.0.join("document/unowned.txt"), b"precious").unwrap();
    assert!(matches!(store.write("r0000000000000002", &Files::new(), None, 30), Err(Error::Invalid(_))));
    assert_eq!(fs::read(temp.0.join("document/unowned.txt")).unwrap(), b"precious");
    assert_eq!(store.read(None).unwrap(), changed);
}

#[test]
fn writing_a_snapshot_preserves_hidden_entries_without_importing_or_reading_them() {
    use std::os::unix::fs::symlink;

    let temp = Temp::new();
    let original = files(&[("source.txt", b"first"), ("nested/asset.bin", &[0, 255, 0])]);
    let mut store = Store::create(&temp.0, "document", &original, 10).unwrap();
    let working = temp.0.join("document");
    fs::create_dir(working.join("nested/.metadata")).unwrap();
    fs::create_dir(working.join("metadata")).unwrap();
    fs::write(working.join("metadata/.notes"), b"existing metadata").unwrap();
    fs::write(working.join(".notes"), b"private").unwrap();
    fs::write(working.join("nested/.notes"), b"nested private").unwrap();
    symlink("missing", working.join(".link")).unwrap();
    symlink("missing", working.join("nested/.metadata/unreadable")).unwrap();
    let changed = files(&[("source.txt", b"second"), ("nested/asset.bin", &[0, 255, 0])]);
    store.write("r0000000000000001", &changed, None, 20).unwrap();
    assert_eq!(store.read(None).unwrap(), changed);
    assert_eq!(store.read(Some("r0000000000000001")).unwrap(), original);
    assert_eq!(fs::read(working.join("source.txt")).unwrap(), b"second");
    assert_eq!(fs::read(working.join(".notes")).unwrap(), b"private");
    assert_eq!(fs::read(working.join("nested/.notes")).unwrap(), b"nested private");
    assert!(fs::symlink_metadata(working.join(".link")).unwrap().is_symlink());
    assert!(fs::symlink_metadata(working.join("nested/.metadata/unreadable")).unwrap().is_symlink());
    let without_nested = files(&[("source.txt", b"third")]);
    store.write("r0000000000000002", &without_nested, None, 30).unwrap();
    assert!(!working.join("nested/asset.bin").exists());
    assert_eq!(fs::read(working.join("nested/.notes")).unwrap(), b"nested private");
    let final_snapshot = files(&[("source.txt", b"fourth")]);
    let revision = store.write("r0000000000000003", &final_snapshot, None, 40).unwrap();
    assert_eq!(fs::read(working.join("metadata/.notes")).unwrap(), b"existing metadata");
    fs::create_dir(working.join("unowned-empty")).unwrap();
    assert!(matches!(store.write(&revision.id, &Files::new(), None, 50), Err(Error::Invalid(_))));
    fs::remove_dir(working.join("unowned-empty")).unwrap();
    fs::write(working.join("metadata/unowned.txt"), b"precious").unwrap();
    assert!(matches!(store.write(&revision.id, &Files::new(), None, 60), Err(Error::Invalid(_))));
    assert_eq!(fs::read(working.join("metadata/unowned.txt")).unwrap(), b"precious");
    fs::remove_file(working.join("metadata/unowned.txt")).unwrap();
    assert!(store.export().unwrap().keys().all(|path| !path.split('/').any(|part| part.starts_with('.'))));
    drop(store);
    let reopened = Store::open(&temp.0).unwrap();
    assert_eq!(reopened.receipt().id, revision.id);
    assert_eq!(reopened.read(None).unwrap(), final_snapshot);
}

#[test]
fn an_interrupted_mirror_is_restored_from_the_last_committed_index() {
    let temp = Temp::new();
    let original = files(&[("old.txt", b"old")]);
    let store = Store::create(&temp.0, "document", &original, 10).unwrap();
    let pending = Revision {
        id: "r0000000000000002".into(),
        parent: Some(store.receipt().id.clone()),
        time_ms: 20,
        label: None,
        prefix: "document".into(),
        files: BTreeMap::from([("new.txt".into(), store.receipt().files["old.txt"].clone())]),
    };
    fs::write(temp.0.join("history/revisions/r0000000000000002.json"), pending.to_json()).unwrap();
    fs::write(temp.0.join("history/pending.json"), pending.to_json()).unwrap();
    fs::remove_file(temp.0.join("document/old.txt")).unwrap();
    fs::write(temp.0.join("document/new.txt"), b"old").unwrap();
    drop(store);
    let reopened = Store::open(&temp.0).unwrap();
    assert_eq!(reopened.read(None).unwrap(), original);
    assert_eq!(reopened.history().unwrap().len(), 1);
    assert!(reopened.read(Some("r0000000000000002")).is_err());
    assert_eq!(fs::read(temp.0.join("document/old.txt")).unwrap(), b"old");
    assert!(!temp.0.join("document/new.txt").exists());
    assert!(!temp.0.join("history/pending.json").exists());
}

fn creation_claim(revision: &Revision, owned: &[&str]) -> Vec<u8> {
    use desen_core::base::json::{self, Json};
    Json::Object(vec![
        ("version".into(), Json::Number(1.0)),
        ("revision".into(), json::parse_bytes(&revision.to_json()).unwrap()),
        ("owned".into(), Json::Array(owned.iter().map(|path| Json::String((*path).into())).collect())),
    ])
    .to_text()
    .into_bytes()
}

#[test]
fn new_and_interrupted_stores_preserve_hidden_destination_entries() {
    use desen_core::base::sha256;
    use std::os::unix::fs::symlink;

    for interrupted in [false, true] {
        let temp = Temp::new();
        fs::create_dir(temp.0.join(".metadata")).unwrap();
        fs::write(temp.0.join(".notes"), b"private").unwrap();
        symlink("missing", temp.0.join(".link")).unwrap();
        symlink("missing", temp.0.join(".metadata/unreadable")).unwrap();
        if interrupted {
            let initial = Revision {
                id: "r0000000000000001".into(),
                parent: None,
                time_ms: 10,
                label: None,
                prefix: "document".into(),
                files: BTreeMap::from([("old.txt".into(), sha256::to_hex(&sha256::sha256(b"old")))]),
            };
            fs::write(temp.0.join("pending-create.json"), creation_claim(&initial, &["old.txt"])).unwrap();
            fs::create_dir(temp.0.join("document")).unwrap();
            fs::write(temp.0.join("document/old.txt"), b"old").unwrap();
            fs::write(temp.0.join("document/.notes"), b"working private").unwrap();
        }
        let current = files(&[("new.txt", b"new")]);
        let store = Store::create(&temp.0, "document", &current, 20).unwrap();
        assert_eq!(store.read(None).unwrap(), current);
        assert_eq!(store.history().unwrap().len(), 1);
        assert_eq!(fs::read(temp.0.join(".notes")).unwrap(), b"private");
        assert!(fs::symlink_metadata(temp.0.join(".link")).unwrap().is_symlink());
        assert!(fs::symlink_metadata(temp.0.join(".metadata/unreadable")).unwrap().is_symlink());
        assert!(!temp.0.join("pending-create.json").exists());
        assert!(!temp.0.join("document/old.txt").exists());
        if interrupted {
            assert_eq!(fs::read(temp.0.join("document/.notes")).unwrap(), b"working private");
        }
        assert!(
            store.export().unwrap().keys().all(|path| !path.split('/').any(|part| part.starts_with('.')))
        );
        assert_eq!(Store::open(&temp.0).unwrap().read(None).unwrap(), current);
    }
}

#[test]
fn interrupted_initial_creation_can_retry_a_changed_snapshot_without_losing_user_files() {
    use desen_core::base::sha256;
    for phase in 0..4 {
        let temp = Temp::new();
        let old_hash = sha256::to_hex(&sha256::sha256(b"old"));
        let initial = Revision {
            id: "r0000000000000001".into(),
            parent: None,
            time_ms: 10,
            label: None,
            prefix: "document".into(),
            files: BTreeMap::from([("old.txt".into(), old_hash.clone())]),
        };
        fs::write(temp.0.join("pending-create.json"), creation_claim(&initial, &["old.txt"])).unwrap();
        if phase >= 1 {
            fs::create_dir_all(temp.0.join("history/objects")).unwrap();
            fs::create_dir_all(temp.0.join("history/revisions")).unwrap();
            fs::write(temp.0.join("history/objects").join(&old_hash), b"old").unwrap();
        }
        if phase >= 2 {
            fs::write(temp.0.join("history/revisions/r0000000000000001.json"), initial.to_json()).unwrap();
            fs::write(temp.0.join("history/pending.json"), initial.to_json()).unwrap();
        }
        if phase >= 3 {
            fs::create_dir(temp.0.join("document")).unwrap();
            fs::write(temp.0.join("document/old.txt"), b"old").unwrap();
            fs::write(temp.0.join("document/precious.txt"), b"user-added").unwrap();
            assert!(Store::create(&temp.0, "document", &files(&[("new.txt", b"new")]), 20).is_err());
            assert_eq!(fs::read(temp.0.join("document/precious.txt")).unwrap(), b"user-added");
            assert!(!temp.0.join("history/index.json").exists());
            fs::remove_file(temp.0.join("document/precious.txt")).unwrap();
        }
        let current = files(&[("new.txt", b"new")]);
        let store = Store::create(&temp.0, "document", &current, 20).unwrap();
        assert_eq!(store.read(None).unwrap(), current);
        assert_eq!(store.history().unwrap().len(), 1);
        assert_eq!(store.receipt().time_ms, 20);
        assert!(!temp.0.join("document/old.txt").exists());
        assert!(!temp.0.join("pending-create.json").exists());
        assert_eq!(Store::open(&temp.0).unwrap().read(None).unwrap(), current);
        assert!(!store.export().unwrap().keys().any(|path| path.contains("pending-create")));
    }
}

#[test]
fn interrupted_creation_cleanup_reopens_the_committed_snapshot_and_cannot_replace_it() {
    let temp = Temp::new();
    let original = files(&[("a.txt", b"one")]);
    let store = Store::create(&temp.0, "document", &original, 10).unwrap();
    let claim = creation_claim(store.receipt(), &["a.txt"]);
    fs::write(temp.0.join("pending-create.json"), &claim).unwrap();
    assert!(matches!(
        Store::create(&temp.0, "document", &files(&[("a.txt", b"two")]), 20),
        Err(Error::NonEmpty)
    ));
    assert_eq!(store.read(None).unwrap(), original);
    let resumed = Store::create(&temp.0, "document", &original, 30).unwrap();
    assert_eq!(resumed.receipt().time_ms, 10);
    assert!(!temp.0.join("pending-create.json").exists());
    fs::write(temp.0.join("pending-create.json"), &claim).unwrap();
    assert_eq!(Store::open(&temp.0).unwrap().read(None).unwrap(), original);
    assert!(!temp.0.join("pending-create.json").exists());
}

#[test]
fn a_committed_index_survives_interrupted_journal_cleanup() {
    let temp = Temp::new();
    let snapshot = files(&[("a.txt", b"one")]);
    let store = Store::create(&temp.0, "document", &snapshot, 10).unwrap();
    fs::write(temp.0.join("history/pending.json"), store.receipt().to_json()).unwrap();
    assert_eq!(Store::open(&temp.0).unwrap().read(None).unwrap(), snapshot);
    assert!(!temp.0.join("history/pending.json").exists());
}

#[test]
fn export_contains_complete_history_and_can_be_reopened_without_temporary_files() {
    let temp = Temp::new();
    let copied = Temp::new();
    let mut store = Store::create(&temp.0, "document", &files(&[("a.txt", b"one")]), 10).unwrap();
    store.write("r0000000000000001", &files(&[("a.txt", b"two")]), Some("two"), 20).unwrap();
    fs::write(temp.0.join("history/pending-write-orphan"), b"unused").unwrap();
    let exported = store.export().unwrap();
    assert!(!exported.keys().any(|path| path.contains("pending")));
    for (path, bytes) in exported {
        let destination = copied.0.join(path);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::write(destination, bytes).unwrap();
    }
    let reopened = Store::open(&copied.0).unwrap();
    assert_eq!(reopened.history().unwrap().len(), 2);
    assert_eq!(reopened.read(Some("r0000000000000001")).unwrap()["a.txt"], b"one");
    assert_eq!(reopened.read(None).unwrap()["a.txt"], b"two");
}

#[test]
fn metadata_rejects_duplicate_keys_and_unsafe_references() {
    assert!(
        Index::from_json(
            br#"{"version":1,"prefix":"document","head":"r0000000000000001","sequence":1,"sequence":2}"#
        )
        .is_err()
    );
    assert!(
        Index::from_json(br#"{"version":1,"prefix":"document","head":"r0000000000000001","sequence":2}"#)
            .is_err()
    );
    let temp = Temp::new();
    let store = Store::create(&temp.0, "document", &files(&[("a.txt", b"a")]), 10).unwrap();
    let mut revision = store.receipt().clone();
    revision.files = BTreeMap::from([("../outside".into(), revision.files["a.txt"].clone())]);
    assert!(Revision::from_json(&revision.to_json()).is_err());
    revision.files = BTreeMap::from([("a.txt".into(), "../outside".into())]);
    assert!(Revision::from_json(&revision.to_json()).is_err());
}

#[test]
fn case_insensitive_volumes_cannot_silently_alias_two_authored_paths() {
    let probe = Temp::new();
    fs::write(probe.0.join("A"), b"probe").unwrap();
    if !probe.0.join("a").exists() {
        return;
    }
    let temp = Temp::new();
    let snapshot = files(&[("A", b"upper"), ("a", b"lower")]);
    assert!(Store::create(&temp.0, "document", &snapshot, 10).is_err());
    assert!(!temp.0.join("history/index.json").exists());
}

#[test]
fn bounded_history_and_export_return_complete_results_or_a_limit_error() {
    let temp = Temp::new();
    let first = files(&[("a.txt", b"first"), ("assets/same.bin", b"shared")]);
    let mut store = Store::create(&temp.0, "document", &first, 10).unwrap();
    let second = files(&[("a.txt", b"second"), ("assets/same.bin", b"shared")]);
    store.write("r0000000000000001", &second, Some("Named"), 20).unwrap();
    let exported = store.export().unwrap();
    let total = exported.iter().map(|(path, bytes)| path.len() + bytes.len()).sum::<usize>();
    assert_eq!(store.export_limited(total, exported.len()).unwrap(), exported);
    assert!(matches!(store.export_limited(total - 1, exported.len()), Err(Error::Limit)));
    assert!(matches!(store.export_limited(total, exported.len() - 1), Err(Error::Limit)));
    let history = store.history().unwrap();
    let metadata = fs::read(temp.0.join("history/index.json")).unwrap().len()
        + history.iter().map(|revision| revision.to_json().len()).sum::<usize>();
    assert_eq!(store.history_limited(2, metadata).unwrap(), history);
    assert!(matches!(store.history_limited(1, metadata), Err(Error::Limit)));
    assert!(matches!(store.history_limited(2, metadata - 1), Err(Error::Limit)));
    assert_eq!(store.read(None).unwrap(), second);
    assert_eq!(store.history().unwrap(), history);
}

#[test]
fn bounded_reads_stop_before_following_history_beyond_the_limit() {
    let temp = Temp::new();
    let snapshot = files(&[("a.txt", b"same")]);
    let mut store = Store::create(&temp.0, "document", &snapshot, 10).unwrap();
    store.write("r0000000000000001", &snapshot, Some("Named"), 20).unwrap();
    fs::remove_file(temp.0.join("history/revisions/r0000000000000001.json")).unwrap();
    assert!(matches!(store.history_limited(1, 4096), Err(Error::Limit)));
    assert!(matches!(store.export_limited(4096, 1), Err(Error::Limit)));
    assert!(matches!(store.history(), Err(Error::Io(_))));
    assert!(matches!(store.export(), Err(Error::Io(_))));
}

#[test]
fn bounded_export_preserves_valid_metadata_without_expanding_it_after_the_read() {
    let temp = Temp::new();
    let snapshot = files(&[("a.txt", b"same")]);
    let store = Store::create(&temp.0, "document", &snapshot, 1_000_000_000_000_000).unwrap();
    let revision_path = temp.0.join("history/revisions/r0000000000000001.json");
    let stored = fs::read_to_string(&revision_path).unwrap().replace("1000000000000000", "1e15");
    fs::write(&revision_path, stored.as_bytes()).unwrap();
    let exported = store.export().unwrap();
    assert_eq!(&exported["history/revisions/r0000000000000001.json"], stored.as_bytes());
    let total = exported.iter().map(|(path, bytes)| path.len() + bytes.len()).sum::<usize>();
    let bounded = store.export_limited(total, exported.len()).unwrap();
    assert_eq!(bounded, exported);
    assert_eq!(bounded.iter().map(|(path, bytes)| path.len() + bytes.len()).sum::<usize>(), total);
    assert!(matches!(store.export_limited(total - 1, exported.len()), Err(Error::Limit)));
}

#[test]
fn compressed_zip_preserves_complete_history_with_bounded_output_and_standard_decoding() {
    let temp = Temp::new();
    let mut random = 0x123456789abcdef0_u64;
    let mut window = vec![0; 32768];
    for byte in &mut window {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        *byte = random as u8;
    }
    window.extend(window.clone());
    let mut snapshot = Files::from([
        ("source.txt".into(), vec![b'a'; 32768]),
        ("assets/window.bin".into(), window),
        ("assets/binary.bin".into(), (0..=255).cycle().take(4096).collect()),
        ("notes/çizim.txt".into(), "Türkçe çizim\n".repeat(128).into_bytes()),
        ("empty.txt".into(), Vec::new()),
    ]);
    let mut store = Store::create_named(&temp.0, "document", &snapshot, "First", 123).unwrap();
    for version in 1..=5 {
        snapshot.get_mut("source.txt").unwrap()[0] = version;
        let expected = store.receipt().id.clone();
        store.write(&expected, &snapshot, Some("Preserved"), 123 + u64::from(version)).unwrap();
    }
    let expected = store.export().unwrap();
    let limit = 192 * 1024;
    assert!(expected.iter().map(|(name, bytes)| name.len() + bytes.len()).sum::<usize>() > limit);
    let zip = store.export_zip_limited(limit, expected.len()).unwrap();
    assert!(zip.len() < limit);
    assert_eq!(store.export_zip_limited(zip.len(), expected.len()).unwrap(), zip);
    assert!(matches!(store.export_zip_limited(zip.len() - 1, expected.len()), Err(Error::Limit)));
    assert!(matches!(store.export_zip_limited(limit, expected.len() - 1), Err(Error::Limit)));
    let archive_path = temp.0.join("archive.zip");
    fs::write(&archive_path, &zip).unwrap();
    let names = desen_core::base::json::Json::Array(
        expected.keys().map(|name| desen_core::base::json::Json::String(name.clone())).collect(),
    );
    let names_path = temp.0.join("names.json");
    fs::write(&names_path, names.to_text()).unwrap();
    let output = std::process::Command::new("python3")
        .args([
            "-c",
            r#"
import json,pathlib,sys,zipfile
root=pathlib.Path(sys.argv[1])
expected=json.loads((root/'names.json').read_bytes())
with zipfile.ZipFile(root/'archive.zip') as archive:
    assert archive.testzip() is None
    assert sorted(archive.namelist())==sorted(expected)
    assert any(entry.compress_type==zipfile.ZIP_DEFLATED for entry in archive.infolist())
    for name in expected:
        assert archive.read(name)==(root/name).read_bytes(),name
"#,
        ])
        .arg(&temp.0)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let history = store.history().unwrap();
    let oldest = history.last().unwrap();
    let hash = &oldest.files["source.txt"];
    fs::write(temp.0.join("history/objects").join(hash), b"corrupt").unwrap();
    assert!(matches!(store.export_zip_limited(limit, expected.len()), Err(Error::Corrupt(_))));
}
