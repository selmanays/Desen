//! The app's data folder and the package's stored values in it (09 §5.5).
//!
//! ```text
//! <data>/storage/<address as 64 lowercase hex>   one blob per address
//! <data>/archives/<sha256 as 64 lowercase hex>.dsnpkg
//!                                               archives by their content
//! <data>/last-good.json                         the last archive that loaded:
//!                                               its hash and provenance
//! <data>/current.json                           the release fetched for the
//!                                               next open, and its build
//!
//! A record names its archive by hash: the archive is written first, then
//! the record replaces the old one in one rename, so the pair is always
//! whole — the old one or the new one.
//! ```
//!
//! The shell sees addresses and blobs only. Every file is replaced whole:
//! written to a temporary file beside it, synced, then renamed over it,
//! and the folder synced, so a crash leaves the old value or the new one.
//! A running app writes stored values on a thread of their own
//! ([`StorageWriter`]).

#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;

use desen_core::base::sha256::{sha256, to_hex};

use crate::Problem;

/// Where one app keeps its data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    root: PathBuf,
}

impl DataDir {
    pub fn new(root: PathBuf) -> DataDir {
        DataDir { root }
    }

    /// The folder for this run: `explicit` (`--data`) when given, else
    /// `~/Library/Application Support/<id>`. `<id>` is the bundle
    /// identifier of a bundled app; in development it is
    /// `desen-dev/<name>-<hash>`, from the package or archive being run,
    /// so a last-good archive never crosses to another package.
    pub fn resolve(
        explicit: Option<&Path>,
        home: Option<&Path>,
        bundle_id: Option<&str>,
        source: Option<&Path>,
    ) -> Result<DataDir, Problem> {
        if let Some(dir) = explicit {
            return Ok(DataDir::new(dir.to_path_buf()));
        }
        let home = home.ok_or_else(|| Problem("HOME is not set; pass --data <dir>".into()))?;
        let support = home.join("Library").join("Application Support");
        let id = match bundle_id.and_then(component) {
            Some(bundle) => PathBuf::from(bundle),
            None => Path::new("desen-dev").join(dev_name(source)?),
        };
        Ok(DataDir::new(support.join(id)))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn storage(&self) -> PathBuf {
        self.root.join("storage")
    }

    /// The archive with SHA-256 `hash` (lowercase hex).
    pub fn archive(&self, hash: &str) -> PathBuf {
        self.root.join("archives").join(format!("{hash}.dsnpkg"))
    }

    /// The record of the last archive that loaded (09 §7.3).
    pub fn last_good_record(&self) -> PathBuf {
        self.root.join("last-good.json")
    }

    /// The last-good archive's file, as its record names it.
    pub fn last_good_archive(&self) -> Option<PathBuf> {
        let record = fs::read(self.last_good_record()).ok()?;
        let hash = desen_core::base::json::parse_bytes(&record).ok()?;
        match hash.get("hash") {
            Some(desen_core::base::json::Json::String(hash)) => Some(self.archive(hash)),
            _ => None,
        }
    }

    /// The record of the release fetched for this build for the next open
    /// (09 §7.4 item 3).
    pub fn current_release(&self) -> PathBuf {
        self.root.join("current.json")
    }

    /// The last-good archive of the earlier layout, kept without a record:
    /// what a shell before the registry check had loaded, a given or the
    /// bundled copy, never a registry release.
    pub fn legacy_last_good(&self) -> PathBuf {
        self.root.join("last-good.dsnpkg")
    }

    /// The name the window's frame is saved under in the user defaults:
    /// one per data folder, so in development, where every package runs
    /// as the same executable with the same defaults, each package's
    /// window keeps its own place and size.
    pub fn frame_name(&self) -> String {
        format!("DesenWindow {}", self.root.display())
    }
}

/// `text` when it is usable as one path component: letters, digits and
/// `-._`, not only dots.
fn component(text: &str) -> Option<&str> {
    let ok = !text.is_empty()
        && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
        && text.chars().any(|c| c != '.');
    ok.then_some(text)
}

/// `<name>-<first 16 hex of the SHA-256 of the canonical path>`, or
/// `default` with no source.
fn dev_name(source: Option<&Path>) -> Result<String, Problem> {
    let Some(source) = source else { return Ok("default".into()) };
    let canonical =
        fs::canonicalize(source).map_err(|e| Problem(format!("cannot resolve {}: {e}", source.display())))?;
    let stem = canonical.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '-' })
        .collect();
    let name = if name.is_empty() { "package".to_string() } else { name };
    let hash = to_hex(&sha256(canonical.as_os_str().as_encoded_bytes()));
    Ok(format!("{name}-{}", &hash[..16]))
}

/// Replaces `path` with `bytes`: a temporary file beside it, synced, then
/// renamed over it, and the folder synced so the rename is on disk too.
/// Creates the parent folder.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), Problem> {
    let fail = |e: std::io::Error| Problem(format!("cannot write {}: {e}", path.display()));
    let parent = path.parent().ok_or_else(|| Problem(format!("{} has no folder", path.display())))?;
    fs::create_dir_all(parent).map_err(fail)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temporary = parent.join(format!(".{name}.tmp"));
    let written = fs::File::create(&temporary).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    if let Err(e) = written.and_then(|()| fs::rename(&temporary, path)) {
        let _ = fs::remove_file(&temporary);
        return Err(fail(e));
    }
    // The new value is in place; only the rename may not be on disk yet.
    fs::File::open(parent)
        .and_then(|folder| folder.sync_all())
        .map_err(|e| Problem(format!("wrote {} but cannot sync its folder: {e}", path.display())))
}

/// Stored values as `launch` carries them: address → blob.
pub type Values = Vec<([u8; 32], Vec<u8>)>;

/// The stored values of the package, one file per address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskStorage {
    dir: PathBuf,
}

impl DiskStorage {
    pub fn new(dir: PathBuf) -> DiskStorage {
        DiskStorage { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Every stored value in address order (09 §4.3 item 3), and what could
    /// not be read. Files whose names are not addresses are not values; a
    /// missing folder is an empty store.
    pub fn snapshot(&self) -> (Values, Vec<Problem>) {
        let mut values = Vec::new();
        let mut problems = Vec::new();
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (values, problems),
            Err(e) => {
                problems.push(Problem(format!("cannot read {}: {e}", self.dir.display())));
                return (values, problems);
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    problems.push(Problem(format!("cannot read {}: {e}", self.dir.display())));
                    continue;
                }
            };
            let Some(key) = entry.file_name().to_str().and_then(address) else { continue };
            match fs::read(entry.path()) {
                Ok(bytes) => values.push((key, bytes)),
                Err(e) => problems.push(Problem(format!("cannot read {}: {e}", entry.path().display()))),
            }
        }
        values.sort_by(|a, b| a.0.cmp(&b.0));
        (values, problems)
    }

    /// `storage-write` (09 §5.5).
    pub fn write(&self, key: &[u8; 32], value: &[u8]) -> Result<(), Problem> {
        write_atomically(&self.dir.join(to_hex(key)), value)
    }

    /// `storage-delete`; an address with no value is already deleted.
    pub fn delete(&self, key: &[u8; 32]) -> Result<(), Problem> {
        let path = self.dir.join(to_hex(key));
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(Problem(format!("cannot delete {}: {e}", path.display()))),
        }
    }
}

/// Where stored values go: the disk, or a test's record.
pub trait Store: Send + 'static {
    fn write(&mut self, key: &[u8; 32], value: &[u8]) -> Result<(), Problem>;
    fn delete(&mut self, key: &[u8; 32]) -> Result<(), Problem>;
}

impl Store for DiskStorage {
    fn write(&mut self, key: &[u8; 32], value: &[u8]) -> Result<(), Problem> {
        DiskStorage::write(self, key, value)
    }

    fn delete(&mut self, key: &[u8; 32]) -> Result<(), Problem> {
        DiskStorage::delete(self, key)
    }
}

/// One change to a stored value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreOp {
    Write { key: [u8; 32], value: Vec<u8> },
    Delete { key: [u8; 32] },
}

impl StoreOp {
    fn key(&self) -> &[u8; 32] {
        match self {
            StoreOp::Write { key, .. } | StoreOp::Delete { key } => key,
        }
    }
}

/// The writer's queue and what it has left to do.
#[derive(Default)]
struct Queue {
    ops: VecDeque<StoreOp>,
    /// An op taken from the queue and not yet done.
    busy: bool,
    /// No more ops come: the thread ends once the queue is empty.
    closed: bool,
    problems: Vec<Problem>,
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

/// Stored values written on a thread of their own, so the main thread
/// never waits for the disk (a synced write takes milliseconds).
///
/// What persistence asks for still holds (09 §5.5, 04 §3.4):
/// - every value is written whole, through a temporary file and a rename,
///   synced, as [`DiskStorage`] writes;
/// - changes go to disk in the order the core sent them, except that a
///   queued change a later change of the same address replaces is
///   skipped: the disk ends as it would have, only sooner, but a crash on
///   the way can leave a later change of one address on disk without an
///   earlier change of another;
/// - a failure is a [`Problem`] the platform reports, never silent;
/// - [`StorageWriter::flush`] waits for everything queued, and dropping
///   the writer does too, so a closing window or a quitting app loses
///   nothing.
pub struct StorageWriter {
    shared: Shared,
    thread: Option<JoinHandle<()>>,
}

impl StorageWriter {
    /// Starts the writer's thread over `store`; `None` when no thread can
    /// be made (the caller writes as it goes then).
    pub fn start<S: Store>(store: S) -> Option<StorageWriter> {
        let shared: Shared = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let for_thread = shared.clone();
        let thread = std::thread::Builder::new()
            .name("desen-storage".into())
            .spawn(move || run(store, &for_thread))
            .ok()?;
        Some(StorageWriter { shared, thread: Some(thread) })
    }

    /// Queues one change; it returns at once.
    pub fn push(&self, op: StoreOp) {
        let (lock, wake) = &*self.shared;
        let mut queue = lock.lock().unwrap_or_else(PoisonError::into_inner);
        queue.ops.push_back(op);
        wake.notify_all();
    }

    /// Waits until every queued change is on disk.
    pub fn flush(&self) {
        let (lock, wake) = &*self.shared;
        let mut queue = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while !queue.ops.is_empty() || queue.busy {
            queue = wake.wait(queue).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// What went wrong since the last call.
    pub fn take_problems(&self) -> Vec<Problem> {
        let (lock, _) = &*self.shared;
        std::mem::take(&mut lock.lock().unwrap_or_else(PoisonError::into_inner).problems)
    }
}

impl Drop for StorageWriter {
    /// Writes everything queued, then ends the thread.
    fn drop(&mut self) {
        {
            let (lock, wake) = &*self.shared;
            lock.lock().unwrap_or_else(PoisonError::into_inner).closed = true;
            wake.notify_all();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The writer's thread: takes the oldest change, skips it when a later one
/// of the same address is queued, and does it outside the lock.
fn run<S: Store>(mut store: S, shared: &Shared) {
    let (lock, wake) = &**shared;
    loop {
        let op = {
            let mut queue = lock.lock().unwrap_or_else(PoisonError::into_inner);
            queue.busy = false;
            wake.notify_all();
            loop {
                if let Some(op) = queue.ops.pop_front() {
                    if queue.ops.iter().any(|later| later.key() == op.key()) {
                        continue;
                    }
                    queue.busy = true;
                    break op;
                }
                if queue.closed {
                    return;
                }
                queue = wake.wait(queue).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let done = match &op {
            StoreOp::Write { key, value } => store.write(key, value),
            StoreOp::Delete { key } => store.delete(key),
        };
        if let Err(problem) = done {
            lock.lock().unwrap_or_else(PoisonError::into_inner).problems.push(problem);
        }
    }
}

/// The address a file name spells: exactly 64 lowercase hex digits.
fn address(name: &str) -> Option<[u8; 32]> {
    let bytes = name.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let digit = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    let mut key = [0u8; 32];
    for (slot, pair) in key.iter_mut().zip(bytes.chunks_exact(2)) {
        *slot = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(key)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fresh folder under the system's temporary folder, removed on drop.
    pub(crate) struct TempDir(pub PathBuf);

    impl TempDir {
        pub(crate) fn new(name: &str) -> TempDir {
            let unique =
                format!("desen-macos-{name}-{}-{:?}", std::process::id(), std::thread::current().id());
            let dir = std::env::temp_dir().join(unique.replace(['(', ')'], ""));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A store that records what it does, tells the test it took a change
    /// and waits for its go before doing it, and fails on one address.
    struct Recorder {
        done: Arc<Mutex<Vec<StoreOp>>>,
        taken: std::sync::mpsc::Sender<()>,
        gate: std::sync::mpsc::Receiver<()>,
        failing: [u8; 32],
    }

    impl Recorder {
        fn step(&mut self, op: StoreOp) -> Result<(), Problem> {
            let _ = self.taken.send(());
            let _ = self.gate.recv();
            if op.key() == &self.failing {
                return Err(Problem("the disk is full".into()));
            }
            self.done.lock().unwrap().push(op);
            Ok(())
        }
    }

    impl Store for Recorder {
        fn write(&mut self, key: &[u8; 32], value: &[u8]) -> Result<(), Problem> {
            self.step(StoreOp::Write { key: *key, value: value.to_vec() })
        }

        fn delete(&mut self, key: &[u8; 32]) -> Result<(), Problem> {
            self.step(StoreOp::Delete { key: *key })
        }
    }

    type Taken = std::sync::mpsc::Receiver<()>;

    fn recorder() -> (Recorder, Arc<Mutex<Vec<StoreOp>>>, std::sync::mpsc::Sender<()>, Taken) {
        let done = Arc::new(Mutex::new(Vec::new()));
        let (go, gate) = std::sync::mpsc::channel();
        let (taken, took) = std::sync::mpsc::channel();
        (Recorder { done: done.clone(), taken, gate, failing: [9; 32] }, done, go, took)
    }

    fn write(key: u8, value: &str) -> StoreOp {
        StoreOp::Write { key: [key; 32], value: value.as_bytes().to_vec() }
    }

    #[test]
    fn the_writer_keeps_the_order_and_skips_what_a_later_change_replaces() {
        let (store, done, go, took) = recorder();
        let writer = StorageWriter::start(store).unwrap();
        // The thread takes the first change and waits at the gate; the
        // rest queue behind it.
        writer.push(write(1, "a1"));
        took.recv().unwrap();
        writer.push(write(2, "b1"));
        writer.push(write(1, "a2"));
        writer.push(StoreOp::Delete { key: [2; 32] });
        writer.push(write(3, "c1"));
        for _ in 0..8 {
            go.send(()).unwrap();
        }
        writer.flush();
        let expected = [write(1, "a1"), write(1, "a2"), StoreOp::Delete { key: [2; 32] }, write(3, "c1")];
        assert_eq!(*done.lock().unwrap(), expected);
        assert!(writer.take_problems().is_empty());
    }

    #[test]
    fn a_failed_write_is_a_problem_and_dropping_writes_everything() {
        let (store, done, go, _took) = recorder();
        let writer = StorageWriter::start(store).unwrap();
        writer.push(write(9, "lost"));
        writer.push(write(4, "kept"));
        for _ in 0..4 {
            go.send(()).unwrap();
        }
        writer.flush();
        assert_eq!(writer.take_problems(), [Problem("the disk is full".into())]);
        assert!(writer.take_problems().is_empty(), "each problem once");
        writer.push(write(5, "at the end"));
        drop(writer);
        assert_eq!(*done.lock().unwrap(), [write(4, "kept"), write(5, "at the end")]);
    }

    #[test]
    fn the_writer_writes_to_disk() {
        let temp = TempDir::new("writer");
        let writer = StorageWriter::start(DiskStorage::new(temp.0.join("storage"))).unwrap();
        writer.push(write(0x0a, "first"));
        writer.push(write(0xbb, "second"));
        writer.push(write(0x0a, "first, again"));
        writer.flush();
        let (values, problems) = DiskStorage::new(temp.0.join("storage")).snapshot();
        assert!(problems.is_empty());
        assert_eq!(values, [([0x0a; 32], b"first, again".to_vec()), ([0xbb; 32], b"second".to_vec())]);
    }

    #[test]
    fn values_round_trip_in_address_order() {
        let temp = TempDir::new("round-trip");
        let storage = DiskStorage::new(temp.0.join("storage"));
        assert_eq!(storage.snapshot(), (Vec::new(), Vec::new()), "no folder yet");
        storage.write(&[0xbb; 32], b"second").unwrap();
        storage.write(&[0x0a; 32], b"first").unwrap();
        storage.write(&[0xbb; 32], b"second, again").unwrap();
        let (values, problems) = storage.snapshot();
        assert!(problems.is_empty());
        assert_eq!(values, [([0x0a; 32], b"first".to_vec()), ([0xbb; 32], b"second, again".to_vec())]);
        storage.delete(&[0x0a; 32]).unwrap();
        storage.delete(&[0x0a; 32]).unwrap();
        assert_eq!(storage.snapshot().0, [([0xbb; 32], b"second, again".to_vec())]);
    }

    #[test]
    fn only_address_names_are_values() {
        let temp = TempDir::new("names");
        let storage = DiskStorage::new(temp.0.clone());
        let key = "0123456789abcdef".repeat(4);
        // (Upper case is left out: the file system may not tell it apart.)
        let not_hex = format!("{}g", &key[1..]);
        for name in [format!("{key}0"), key[1..].to_string(), not_hex, format!(".{key}.tmp"), "notes".into()]
        {
            fs::write(temp.0.join(name), b"x").unwrap();
        }
        fs::write(temp.0.join(&key), b"value").unwrap();
        let (values, problems) = storage.snapshot();
        assert!(problems.is_empty());
        assert_eq!(values.len(), 1);
        assert_eq!(to_hex(&values[0].0), key);
        assert_eq!(values[0].1, b"value");
    }

    #[test]
    fn failures_are_problems_not_panics() {
        let temp = TempDir::new("failures");
        // A file where the storage folder should be.
        fs::write(temp.0.join("storage"), b"in the way").unwrap();
        let storage = DiskStorage::new(temp.0.join("storage"));
        assert!(storage.write(&[1; 32], b"x").is_err());
        let (values, problems) = storage.snapshot();
        assert!(values.is_empty());
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn writes_replace_whole_files() {
        let temp = TempDir::new("atomic");
        let path = temp.0.join("nested").join("last-good.dsnpkg");
        write_atomically(&path, b"one").unwrap();
        write_atomically(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        let names: Vec<_> =
            fs::read_dir(temp.0.join("nested")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["last-good.dsnpkg"], "no temporary file is left");
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_synced_is_its_own_problem() {
        use std::os::unix::fs::PermissionsExt;
        let temp = TempDir::new("unsynced");
        let folder = temp.0.join("storage");
        fs::create_dir_all(&folder).unwrap();
        // Files can be made and renamed in the folder, but it cannot be
        // opened to sync it.
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o300)).unwrap();
        let path = folder.join("value");
        let written = write_atomically(&path, b"new");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        let problem = written.unwrap_err().0;
        assert!(
            problem.starts_with(&format!("wrote {} but cannot sync its folder", path.display())),
            "{problem}"
        );
        assert_eq!(fs::read(&path).unwrap(), b"new", "the value is in place");
    }

    #[test]
    fn the_data_folder_is_per_app_and_per_package_in_development() {
        let temp = TempDir::new("data");
        let home = temp.0.join("home");
        let support = home.join("Library/Application Support");
        let explicit =
            DataDir::resolve(Some(Path::new("/tmp/x")), Some(&home), Some("com.a.b"), None).unwrap();
        assert_eq!(explicit.root(), Path::new("/tmp/x"));
        let bundled = DataDir::resolve(None, Some(&home), Some("com.example.notes"), None).unwrap();
        assert_eq!(bundled.root(), support.join("com.example.notes"));
        assert_eq!(bundled.storage(), support.join("com.example.notes/storage"));
        assert_eq!(bundled.last_good_record(), support.join("com.example.notes/last-good.json"));
        assert_eq!(bundled.archive("ab"), support.join("com.example.notes/archives/ab.dsnpkg"));
        let a = temp.0.join("notes.desen");
        let b = temp.0.join("other").join("notes.desen");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let dev_a = DataDir::resolve(None, Some(&home), None, Some(&a)).unwrap();
        let dev_b = DataDir::resolve(None, Some(&home), Some(".."), Some(&b)).unwrap();
        let name =
            dev_a.root().strip_prefix(support.join("desen-dev")).unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("notes-") && name.len() == "notes-".len() + 16, "{name}");
        assert_ne!(dev_a, dev_b, "two packages with one name keep apart");
        let again =
            DataDir::resolve(None, Some(&home), None, Some(&temp.0.join("other/../notes.desen"))).unwrap();
        assert_eq!(dev_a, again, "the canonical path decides");
        let none = DataDir::resolve(None, Some(&home), None, None).unwrap();
        assert_eq!(none.root(), support.join("desen-dev/default"));
        // Each package's window keeps its own frame.
        assert_ne!(dev_a.frame_name(), dev_b.frame_name());
        assert_eq!(dev_a.frame_name(), again.frame_name());
        assert!(bundled.frame_name().ends_with("/com.example.notes"), "{}", bundled.frame_name());
        assert!(DataDir::resolve(None, None, None, None).is_err());
        assert!(DataDir::resolve(None, Some(&home), None, Some(&temp.0.join("missing"))).is_err());
    }
}
