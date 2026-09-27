//! The app's data folder and the package's stored values in it (09 §5.5).
//!
//! ```text
//! <data>/storage/<address as 64 lowercase hex>   one blob per address
//! <data>/last-good.dsnpkg                       the last archive that loaded
//! ```
//!
//! The shell sees addresses and blobs only. Every file is replaced whole:
//! written to a temporary file beside it, then renamed over it, so a crash
//! leaves the old value or the new one.

#![forbid(unsafe_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use desen_core::base::sha256::{sha256, to_hex};

use super::Problem;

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

    pub fn last_good(&self) -> PathBuf {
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
/// renamed over it. Creates the parent folder.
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
    Ok(())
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
        assert_eq!(bundled.last_good(), support.join("com.example.notes/last-good.dsnpkg"));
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
