//! Durable, capability-owned file stores. A worker serializes I/O; the
//! main thread only chooses locations and delivers completed receipts.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};

use desen_frame::{DataErrorKind, DataPart, DataReply, ReplyValue, StoreFile, StoreOperation};
use desen_store::{Files, Revision, Store};

pub struct Job {
    pub id: u64,
    pub operation: StoreOperation,
    pub token: Option<String>,
    pub path: Option<PathBuf>,
    pub prefix: Option<String>,
    pub revision: Option<String>,
    pub label: Option<String>,
    pub files: Vec<StoreFile>,
}

pub struct FileStoreWorker {
    send: Option<Sender<Job>>,
    receive: Receiver<DataReply>,
    thread: Option<JoinHandle<()>>,
    pending: usize,
}

impl Default for FileStoreWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl FileStoreWorker {
    pub fn new() -> Self {
        let (send, jobs) = mpsc::channel::<Job>();
        let (replies, receive) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("desen-file-store".into())
            .spawn(move || {
                let mut stores = BTreeMap::<String, Store>::new();
                let mut next = 1_u64;
                for job in jobs {
                    let result = run(&job, &mut stores, &mut next);
                    let part = match result {
                        Ok(value) => DataPart::End { value },
                        Err(error) => DataPart::Error { kind: error.kind, message: error.message },
                    };
                    if replies.send(DataReply { request: job.id, part }).is_err() {
                        break;
                    }
                }
            })
            .ok();
        Self { send: thread.as_ref().map(|_| send), receive, thread, pending: 0 }
    }

    pub fn submit(&mut self, job: Job) -> Result<(), String> {
        self.send
            .as_ref()
            .ok_or("file store worker unavailable")?
            .send(job)
            .map_err(|_| "file store worker stopped")?;
        self.pending += 1;
        Ok(())
    }

    pub fn pending(&self) -> bool {
        self.pending != 0
    }

    pub fn take(&mut self) -> Vec<DataReply> {
        let replies = self.receive.try_iter().collect::<Vec<_>>();
        self.pending = self.pending.saturating_sub(replies.len());
        replies
    }
}

impl Drop for FileStoreWorker {
    fn drop(&mut self) {
        self.send.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Failure {
    kind: DataErrorKind,
    message: String,
}
impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self { kind: DataErrorKind::Network, message }
    }
}
impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        message.to_string().into()
    }
}
impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        error.to_string().into()
    }
}
impl From<super::Problem> for Failure {
    fn from(error: super::Problem) -> Self {
        error.0.into()
    }
}
impl From<desen_store::Error> for Failure {
    fn from(error: desen_store::Error) -> Self {
        let kind = match &error {
            desen_store::Error::Conflict { .. } => DataErrorKind::Conflict,
            desen_store::Error::Unsupported => DataErrorKind::Unsupported,
            desen_store::Error::Io(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                DataErrorKind::Denied
            }
            _ => DataErrorKind::Network,
        };
        Self { kind, message: error.to_string() }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| u64::try_from(time.as_millis()).unwrap_or(u64::MAX))
}

fn record(fields: Vec<(&str, ReplyValue)>) -> ReplyValue {
    ReplyValue::Record(fields.into_iter().map(|(key, value)| (key.into(), value)).collect())
}

fn receipt(store: &Store, token: &str, revision: &Revision) -> ReplyValue {
    record(vec![
        ("store", ReplyValue::Text(token.into())),
        ("location", ReplyValue::Text(store.root().display().to_string())),
        ("prefix", ReplyValue::Text(revision.prefix.clone())),
        ("revision", ReplyValue::Text(revision.id.clone())),
        ("time", ReplyValue::Number(revision.time_ms as f64)),
        ("label", revision.label.as_ref().map_or(ReplyValue::None, |label| ReplyValue::Text(label.clone()))),
    ])
}

fn read(store: &Store, token: &str, revision: Option<&str>) -> Result<ReplyValue, Failure> {
    let selected = store
        .history()?
        .into_iter()
        .find(|entry| revision.is_none_or(|id| entry.id == id))
        .ok_or("revision not found")?;
    let files = store.read(Some(&selected.id))?;
    validate_reply_files(&files)?;
    validate_snapshot(
        &files,
        token,
        &store.root().display().to_string(),
        &selected.prefix,
        &selected.id,
        selected.label.as_deref(),
    )?;
    let mut result = match receipt(store, token, &selected) {
        ReplyValue::Record(fields) => fields,
        _ => unreachable!(),
    };
    result.push(("files".into(), file_values(files)));
    Ok(ReplyValue::Record(result))
}

fn file_values(files: Files) -> ReplyValue {
    ReplyValue::Record(
        files
            .into_iter()
            .map(|(path, bytes)| {
                let file = desen_frame::File {
                    reference: 0,
                    name: path.rsplit('/').next().unwrap_or(&path).into(),
                    mime_type: "application/octet-stream".into(),
                    size: bytes.len() as u64,
                    bytes: Some(bytes),
                };
                (path, ReplyValue::File(file))
            })
            .collect(),
    )
}

#[cfg(target_os = "macos")]
fn ordinary_directory(path: &std::path::Path) -> Result<ReplyValue, Failure> {
    let directory = crate::files::Directory::open(path)?;
    let mut files = Files::new();
    let mut size = "files".len();
    for (key, path) in directory.visible_paths()? {
        size = size.saturating_add(key.len());
        let limit = (crate::files::RESPONSE_SIZE as usize)
            .checked_sub(size)
            .ok_or("the files exceed the response limit")?;
        let bytes = directory.read(&path, limit as u64)?;
        size += bytes.len();
        files.insert(key, bytes);
    }
    Ok(record(vec![("files", file_values(files))]))
}

#[cfg(not(target_os = "macos"))]
fn ordinary_directory(_path: &std::path::Path) -> Result<ReplyValue, Failure> {
    Err(Failure {
        kind: DataErrorKind::Unsupported,
        message: "secure directory reading is unavailable on this platform".into(),
    })
}

fn validate_reply_files(files: &Files) -> Result<(), Failure> {
    let size = files
        .iter()
        .fold(0usize, |size, (path, bytes)| size.saturating_add(path.len()).saturating_add(bytes.len()));
    if size > 16 * 1024 * 1024 {
        return Err("the files exceed the response limit".into());
    }
    Ok(())
}

fn validate_snapshot(
    files: &Files,
    token: &str,
    location: &str,
    prefix: &str,
    revision: &str,
    label: Option<&str>,
) -> Result<(), Failure> {
    let keys = ["store", "location", "prefix", "revision", "time", "label", "files"]
        .iter()
        .map(|key| key.len())
        .sum::<usize>();
    let size = files.iter().fold(
        keys.saturating_add(token.len())
            .saturating_add(location.len())
            .saturating_add(prefix.len())
            .saturating_add(revision.len())
            .saturating_add(label.map_or(0, str::len)),
        |size, (path, bytes)| size.saturating_add(path.len()).saturating_add(bytes.len()),
    );
    if size > 16 * 1024 * 1024 {
        return Err("the snapshot receipt exceeds the response limit".into());
    }
    Ok(())
}

fn run(job: &Job, stores: &mut BTreeMap<String, Store>, next: &mut u64) -> Result<ReplyValue, Failure> {
    if matches!(job.operation, StoreOperation::Create | StoreOperation::Open) {
        let path = job.path.as_ref().ok_or("no selected location")?;
        let token = format!("store-{next}");
        let store = if job.operation == StoreOperation::Create {
            let files: Files = job.files.iter().map(|file| (file.path.clone(), file.bytes.clone())).collect();
            validate_reply_files(&files)?;
            validate_snapshot(
                &files,
                &token,
                &path.display().to_string(),
                job.prefix.as_deref().ok_or("no folder prefix")?,
                "r0000000000000001",
                None,
            )?;
            Store::create(path, job.prefix.as_deref().ok_or("no folder prefix")?, &files, now())
        } else {
            match Store::open_if_present(path)? {
                Some(store) => Ok(store),
                None => return ordinary_directory(path),
            }
        }?;
        *next += 1;
        let value = read(&store, &token, None)?;
        stores.insert(token, store);
        return Ok(value);
    }
    let token = job
        .token
        .as_deref()
        .ok_or_else(|| Failure { kind: DataErrorKind::Denied, message: "no store capability".into() })?;
    let store = stores.get_mut(token).ok_or_else(|| Failure {
        kind: DataErrorKind::Denied,
        message: "unknown store capability for this running package".into(),
    })?;
    match job.operation {
        StoreOperation::Read => read(store, token, job.revision.as_deref()),
        StoreOperation::Write => {
            let files: Files = job.files.iter().map(|file| (file.path.clone(), file.bytes.clone())).collect();
            validate_reply_files(&files)?;
            validate_snapshot(
                &files,
                token,
                &store.root().display().to_string(),
                &store.receipt().prefix,
                &store.receipt().id,
                job.label.as_deref(),
            )?;
            let revision = store.write(
                job.revision.as_deref().ok_or("no base revision")?,
                &files,
                job.label.as_deref(),
                now(),
            )?;
            Ok(receipt(store, token, &revision))
        }
        StoreOperation::History => Ok(ReplyValue::List(
            store
                .history()?
                .iter()
                .map(|revision| {
                    record(vec![
                        ("revision", ReplyValue::Text(revision.id.clone())),
                        ("time", ReplyValue::Number(revision.time_ms as f64)),
                        (
                            "label",
                            revision
                                .label
                                .as_ref()
                                .map_or(ReplyValue::None, |label| ReplyValue::Text(label.clone())),
                        ),
                    ])
                })
                .collect(),
        )),
        StoreOperation::Export => {
            let path = job.path.as_ref().ok_or("no selected export file")?;
            let files = store.export()?;
            let index = desen_core::base::json::parse_bytes(
                files.get("history/index.json").ok_or("export has no history index")?,
            )
            .map_err(|error| error.to_string())?;
            let Some(desen_core::base::json::Json::String(head)) = index.get("head") else {
                return Err("export has no current revision".into());
            };
            let revision = Revision::from_json(
                files
                    .get(&format!("history/revisions/{head}.json"))
                    .ok_or("export has no current revision metadata")?,
            )?;
            let bytes = zip(&files)?;
            super::storage::write_atomically(path, &bytes)?;
            Ok(receipt(store, token, &revision))
        }
        StoreOperation::Create | StoreOperation::Open => unreachable!(),
    }
}

/// Uncompressed ZIP records preserve arbitrary binary objects without a
/// platform compressor or a product dependency.
fn zip(files: &Files) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, bytes) in files {
        let name = name.as_bytes();
        let name_len = u16::try_from(name.len()).map_err(|_| "export path too long")?;
        let size = u32::try_from(bytes.len()).map_err(|_| "export file too large")?;
        let offset = u32::try_from(out.len()).map_err(|_| "export too large")?;
        let mut crc = !0_u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb88320_u32 & (0_u32.wrapping_sub(crc & 1)));
            }
        }
        let crc = !crc;
        out.extend(0x04034b50_u32.to_le_bytes());
        for v in [20_u16, 0x800, 0, 0, 0x21] {
            out.extend(v.to_le_bytes());
        }
        for v in [crc, size, size] {
            out.extend(v.to_le_bytes());
        }
        out.extend(name_len.to_le_bytes());
        out.extend(0_u16.to_le_bytes());
        out.extend(name);
        out.extend(bytes);
        central.extend(0x02014b50_u32.to_le_bytes());
        for v in [20_u16, 20, 0x800, 0, 0, 0x21] {
            central.extend(v.to_le_bytes());
        }
        for v in [crc, size, size] {
            central.extend(v.to_le_bytes());
        }
        for v in [name_len, 0, 0, 0, 0] {
            central.extend(v.to_le_bytes());
        }
        central.extend(0_u32.to_le_bytes());
        central.extend(offset.to_le_bytes());
        central.extend(name);
    }
    let offset = u32::try_from(out.len()).map_err(|_| "export too large")?;
    let size = u32::try_from(central.len()).map_err(|_| "export too large")?;
    let count = u16::try_from(files.len()).map_err(|_| "too many export files")?;
    out.extend(central);
    out.extend(0x06054b50_u32.to_le_bytes());
    out.extend(0_u16.to_le_bytes());
    out.extend(0_u16.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend(offset.to_le_bytes());
    out.extend(0_u16.to_le_bytes());
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn field<'a>(value: &'a ReplyValue, key: &str) -> &'a ReplyValue {
        let ReplyValue::Record(fields) = value else { panic!("record receipt") };
        &fields.iter().find(|(name, _)| name == key).unwrap().1
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn ordinary_store_open_skips_hidden_entries_before_reading_them() {
        use std::fs;
        use std::os::unix::fs::symlink;

        use crate::runtime::storage::tests::TempDir;

        let plain = TempDir::new("store-open-hidden");
        fs::create_dir_all(plain.0.join("nested/.metadata")).unwrap();
        fs::write(plain.0.join("source.txt"), b"authored").unwrap();
        fs::write(plain.0.join(".notes"), b"private").unwrap();
        fs::write(plain.0.join("nested/.notes"), b"nested private").unwrap();
        fs::write(plain.0.join("nested/asset.bin"), [0, 255, 0]).unwrap();
        let directory = crate::files::Directory::open(&plain.0).unwrap();
        assert!(directory.paths().unwrap().iter().any(|(key, _)| key == ".notes"));
        symlink("missing", plain.0.join("nested/.metadata/unreadable")).unwrap();
        symlink("missing", plain.0.join(".link")).unwrap();
        let job = Job {
            id: 1,
            operation: StoreOperation::Open,
            token: None,
            path: Some(plain.0.clone()),
            prefix: None,
            revision: None,
            label: None,
            files: Vec::new(),
        };
        let result =
            run(&job, &mut BTreeMap::new(), &mut 1).unwrap_or_else(|error| panic!("{}", error.message));
        let ReplyValue::Record(files) = field(&result, "files") else { panic!("ordinary files") };
        assert_eq!(
            files.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
            ["nested/asset.bin", "source.txt"]
        );
        assert_eq!(fs::read(plain.0.join(".notes")).unwrap(), b"private");
        assert_eq!(fs::read(plain.0.join("nested/.notes")).unwrap(), b"nested private");
        assert!(fs::symlink_metadata(plain.0.join(".link")).unwrap().is_symlink());
        assert!(fs::symlink_metadata(plain.0.join("nested/.metadata/unreadable")).unwrap().is_symlink());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn one_open_reads_ordinary_files_and_saved_history_without_downgrading_invalid_history() {
        use std::fs;
        use std::os::unix::fs::symlink;

        use crate::runtime::storage::tests::TempDir;

        let plain = TempDir::new("store-open-ordinary");
        fs::create_dir(plain.0.join("nested")).unwrap();
        fs::write(plain.0.join("source.txt"), b"authored").unwrap();
        fs::write(plain.0.join("nested/asset.bin"), [0, 255, 0]).unwrap();
        let open = |path: PathBuf| Job {
            id: 1,
            operation: StoreOperation::Open,
            token: None,
            path: Some(path),
            prefix: None,
            revision: None,
            label: None,
            files: Vec::new(),
        };
        let mut stores = BTreeMap::new();
        let mut next = 1;
        let result = run(&open(plain.0.clone()), &mut stores, &mut next)
            .unwrap_or_else(|error| panic!("{}", error.message));
        let ReplyValue::Record(fields) = &result else { panic!("ordinary directory reply") };
        assert_eq!(fields.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), ["files"]);
        let ReplyValue::Record(files) = field(&result, "files") else { panic!("ordinary files") };
        assert_eq!(
            files.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
            ["nested/asset.bin", "source.txt"]
        );
        let ReplyValue::File(binary) = &files[0].1 else { panic!("binary file") };
        assert_eq!(binary.bytes.as_deref(), Some([0, 255, 0].as_slice()));
        assert_eq!(fs::read(plain.0.join("source.txt")).unwrap(), b"authored");
        assert_eq!(fs::read(plain.0.join("nested/asset.bin")).unwrap(), [0, 255, 0]);
        assert_eq!(fs::read_dir(&plain.0).unwrap().count(), 2, "opening writes no marker or store");
        assert!(stores.is_empty(), "an ordinary directory grants no writable store capability");
        assert_eq!(next, 1);

        let saved = TempDir::new("store-open-versioned");
        let snapshot = Files::from([("source.txt".into(), b"committed".to_vec())]);
        let original = Store::create_named(&saved.0, "source", &snapshot, "Saved point", 123).unwrap();
        let revision = original.receipt().id.clone();
        drop(original);
        let result = run(&open(saved.0.clone()), &mut stores, &mut next)
            .unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(field(&result, "revision"), &ReplyValue::Text(revision));
        assert_eq!(field(&result, "label"), &ReplyValue::Text("Saved point".into()));
        assert_eq!(field(&result, "time"), &ReplyValue::Number(123.0));
        assert_eq!(stores.len(), 1);
        assert_eq!(next, 2);

        let source_only = run(&open(saved.0.join("source")), &mut stores, &mut next)
            .unwrap_or_else(|error| panic!("{}", error.message));
        let ReplyValue::Record(fields) = source_only else { panic!("selected source reply") };
        assert_eq!(fields.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), ["files"]);
        assert_eq!(stores.len(), 1, "a sibling history is outside the selected directory");
        assert_eq!(next, 2);

        let corrupt = TempDir::new("store-open-corrupt");
        fs::create_dir(corrupt.0.join("history")).unwrap();
        fs::write(corrupt.0.join("history/index.json"), b"not JSON").unwrap();
        let incomplete = TempDir::new("store-open-incomplete");
        fs::create_dir(incomplete.0.join("history")).unwrap();
        let creating = TempDir::new("store-open-creating");
        fs::write(creating.0.join("pending-create.json"), b"uncommitted").unwrap();
        let linked_history = TempDir::new("store-open-linked-history");
        symlink(saved.0.join("history"), linked_history.0.join("history")).unwrap();
        let linked_index = TempDir::new("store-open-linked-index");
        fs::create_dir(linked_index.0.join("history")).unwrap();
        symlink(saved.0.join("history/index.json"), linked_index.0.join("history/index.json")).unwrap();
        for folder in [&corrupt.0, &incomplete.0, &creating.0, &linked_history.0, &linked_index.0] {
            assert!(run(&open(folder.clone()), &mut stores, &mut next).is_err());
            assert_eq!(stores.len(), 1, "a failed open cannot grant a store capability");
            assert_eq!(next, 2);
        }
        assert_eq!(fs::read(corrupt.0.join("history/index.json")).unwrap(), b"not JSON");
        assert_eq!(fs::read(creating.0.join("pending-create.json")).unwrap(), b"uncommitted");
        assert_eq!(fs::read_dir(incomplete.0.join("history")).unwrap().count(), 0);

        let oversized = TempDir::new("store-open-reply-limit");
        fs::File::create(oversized.0.join("a")).unwrap().set_len(crate::files::RESPONSE_SIZE - 1).unwrap();
        assert!(
            run(&open(oversized.0.clone()), &mut stores, &mut next).is_err(),
            "the files key also consumes reply bytes"
        );
        assert_eq!(fs::read_dir(&oversized.0).unwrap().count(), 1);
        assert_eq!(stores.len(), 1);
        assert_eq!(next, 2);
    }

    #[test]
    fn read_receipts_describe_the_selected_immutable_revision_after_another_writer_commits() {
        let path = std::env::temp_dir().join(format!("desen-native-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).unwrap();
        let first = Files::from([("draft.dsn".into(), b"first".to_vec())]);
        let store = Store::create_named(&path, "design.desen", &first, "First", 10).unwrap();
        let old_id = store.receipt().id.clone();
        let mut another = Store::open(&path).unwrap();
        let revision = another
            .write(&old_id, &Files::from([("draft.dsn".into(), b"second".to_vec())]), Some("Second"), 20)
            .unwrap();
        let latest = read(&store, "capability", None).unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(field(&latest, "revision"), &ReplyValue::Text(revision.id));
        assert_eq!(field(&latest, "label"), &ReplyValue::Text("Second".into()));
        assert_eq!(field(&latest, "time"), &ReplyValue::Number(20.0));
        let old =
            read(&store, "capability", Some(&old_id)).unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(field(&old, "label"), &ReplyValue::Text("First".into()));
        assert_eq!(field(&old, "time"), &ReplyValue::Number(10.0));
        let ReplyValue::Record(files) = field(&old, "files") else { panic!("files") };
        let ReplyValue::File(file) = &files[0].1 else { panic!("immutable file") };
        assert_eq!(file.bytes.as_deref(), Some(b"first".as_slice()));
        drop(another);
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn native_store_conflicts_and_unknown_capabilities_keep_their_public_error_kinds() {
        let conflict: Failure =
            desen_store::Error::Conflict { expected: "old".into(), actual: "new".into() }.into();
        assert_eq!(conflict.kind, DataErrorKind::Conflict);
        let job = Job {
            id: 1,
            operation: StoreOperation::Read,
            token: Some("foreign".into()),
            path: None,
            prefix: None,
            revision: None,
            label: None,
            files: Vec::new(),
        };
        let error = run(&job, &mut BTreeMap::new(), &mut 1).err().unwrap();
        assert_eq!(error.kind, DataErrorKind::Denied);
    }

    #[test]
    fn an_oversized_first_receipt_cannot_commit_an_unacknowledgeable_snapshot() {
        let path = std::env::temp_dir().join(format!("desen-native-store-limit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).unwrap();
        let job = Job {
            id: 1,
            operation: StoreOperation::Create,
            token: None,
            path: Some(path.clone()),
            prefix: Some("design.desen".into()),
            revision: None,
            label: None,
            files: vec![StoreFile { path: "a".into(), bytes: vec![0; 16 * 1024 * 1024 - 1] }],
        };
        let error = run(&job, &mut BTreeMap::new(), &mut 1).err().unwrap();
        assert!(error.message.contains("receipt"));
        assert_eq!(std::fs::read_dir(&path).unwrap().count(), 0);
        std::fs::remove_dir_all(path).unwrap();
    }
}
