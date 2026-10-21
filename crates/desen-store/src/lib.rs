//! A durable, versioned directory of ordinary files. The current file tree
//! is a mirror; the atomically published history index is authoritative.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use desen_core::base::json::{self, Json};
#[cfg(any(target_vendor = "apple", target_os = "linux"))]
use desen_core::base::sha256;

mod deflate;
#[cfg(any(target_vendor = "apple", target_os = "linux"))]
mod platform;
mod zip;
pub use zip::zip_limited;

pub type Files = BTreeMap<String, Vec<u8>>;
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_METADATA_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_LABEL_BYTES: usize = 16 * 1024;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Invalid(String),
    Corrupt(String),
    Conflict { expected: String, actual: String },
    NonEmpty,
    Limit,
    Unsupported,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "cannot access the file store: {error}"),
            Self::Invalid(detail) => write!(f, "invalid file store input: {detail}"),
            Self::Corrupt(detail) => write!(f, "corrupt file store: {detail}"),
            Self::Conflict { expected, actual } => {
                write!(f, "file store changed: expected {expected}, found {actual}")
            }
            Self::NonEmpty => write!(f, "a new file store needs an empty destination directory"),
            Self::Limit => write!(f, "file store read exceeds the requested byte or entry limit"),
            Self::Unsupported => write!(f, "secure directory storage is unavailable on this platform"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

/// An exclusive advisory lock held until this value is dropped.
pub struct DirectoryLock {
    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    _lock: platform::Lock,
}

/// Creates and locks a relative directory beneath an existing root without
/// following symlinks. Use a separate directory when coordinating Store calls.
pub fn lock_directory(root: impl AsRef<Path>, path: &str) -> Result<DirectoryLock, Error> {
    validate_path(path)?;
    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    {
        Ok(DirectoryLock { _lock: platform::lock_directory(root.as_ref(), path)? })
    }
    #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
    {
        let _ = root;
        Err(Error::Unsupported)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    pub id: String,
    pub parent: Option<String>,
    pub time_ms: u64,
    pub label: Option<String>,
    pub prefix: String,
    pub files: BTreeMap<String, String>,
}

impl Revision {
    pub fn to_json(&self) -> Vec<u8> {
        Json::Object(vec![
            ("id".into(), Json::String(self.id.clone())),
            ("parent".into(), optional_text(self.parent.as_deref())),
            ("time_ms".into(), Json::Number(self.time_ms as f64)),
            ("label".into(), optional_text(self.label.as_deref())),
            ("prefix".into(), Json::String(self.prefix.clone())),
            (
                "files".into(),
                Json::Object(
                    self.files
                        .iter()
                        .map(|(name, hash)| (name.clone(), Json::String(hash.clone())))
                        .collect(),
                ),
            ),
        ])
        .to_text()
        .into_bytes()
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, Error> {
        let value = parse_metadata(bytes)?;
        exact_members(&value, &["id", "parent", "time_ms", "label", "prefix", "files"])?;
        let id = text(&value, "id")?.to_owned();
        sequence(&id)?;
        let parent = nullable_text(&value, "parent")?;
        if let Some(parent) = &parent
            && sequence(parent)? >= sequence(&id)?
        {
            return Err(Error::Corrupt("revision parent does not precede its child".into()));
        }
        let prefix = text(&value, "prefix")?.to_owned();
        validate_prefix(&prefix).map_err(as_corrupt)?;
        let label = nullable_text(&value, "label")?;
        validate_label(label.as_deref()).map_err(as_corrupt)?;
        let Some(Json::Object(members)) = value.get("files") else {
            return Err(Error::Corrupt("revision file references are not an object".into()));
        };
        let mut files = BTreeMap::new();
        for (path, value) in members {
            validate_path(path).map_err(as_corrupt)?;
            let Json::String(hash) = value else {
                return Err(Error::Corrupt("a file reference is not a hash".into()));
            };
            validate_hash(hash)?;
            if files.insert(path.clone(), hash.clone()).is_some() {
                return Err(Error::Corrupt("a file reference repeats".into()));
            }
        }
        validate_tree(files.keys().map(String::as_str)).map_err(as_corrupt)?;
        Ok(Self { id, parent, time_ms: integer(&value, "time_ms")?, label, prefix, files })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    pub prefix: String,
    pub head: String,
    pub sequence: u64,
}

impl Index {
    pub fn to_json(&self) -> Vec<u8> {
        Json::Object(vec![
            ("version".into(), Json::Number(1.0)),
            ("prefix".into(), Json::String(self.prefix.clone())),
            ("head".into(), Json::String(self.head.clone())),
            ("sequence".into(), Json::Number(self.sequence as f64)),
        ])
        .to_text()
        .into_bytes()
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, Error> {
        let value = parse_metadata(bytes)?;
        exact_members(&value, &["version", "prefix", "head", "sequence"])?;
        if integer(&value, "version")? != 1 {
            return Err(Error::Corrupt("unsupported history format".into()));
        }
        let prefix = text(&value, "prefix")?.to_owned();
        validate_prefix(&prefix).map_err(as_corrupt)?;
        let head = text(&value, "head")?.to_owned();
        let number = integer(&value, "sequence")?;
        if sequence(&head)? != number {
            return Err(Error::Corrupt("history head and sequence disagree".into()));
        }
        Ok(Self { prefix, head, sequence: number })
    }
}

pub fn revision_id(number: u64) -> Result<String, Error> {
    if number == 0 || number > 9_007_199_254_740_991 {
        return Err(Error::Invalid("revision sequence is out of range".into()));
    }
    Ok(format!("r{number:016}"))
}

fn sequence(id: &str) -> Result<u64, Error> {
    if id.len() != 17 || !id.starts_with('r') || !id[1..].bytes().all(|c| c.is_ascii_digit()) {
        return Err(Error::Corrupt("invalid revision identifier".into()));
    }
    let number = id[1..].parse::<u64>().map_err(|_| Error::Corrupt("invalid revision sequence".into()))?;
    if number == 0 || number > 9_007_199_254_740_991 {
        return Err(Error::Corrupt("revision sequence is out of range".into()));
    }
    Ok(number)
}

fn optional_text(value: Option<&str>) -> Json {
    value.map_or(Json::Null, |text| Json::String(text.into()))
}

fn parse_metadata(bytes: &[u8]) -> Result<Json, Error> {
    if bytes.len() > MAX_METADATA_BYTES {
        return Err(Error::Corrupt("history metadata is too large".into()));
    }
    json::parse_bytes(bytes).map_err(|error| Error::Corrupt(error.to_string()))
}

fn exact_members(value: &Json, names: &[&str]) -> Result<(), Error> {
    let Json::Object(members) = value else {
        return Err(Error::Corrupt("history metadata is not an object".into()));
    };
    if members.len() != names.len()
        || names.iter().any(|name| members.iter().filter(|(key, _)| key == name).count() != 1)
    {
        return Err(Error::Corrupt("unexpected or repeated history metadata fields".into()));
    }
    Ok(())
}

fn text<'a>(value: &'a Json, name: &str) -> Result<&'a str, Error> {
    match value.get(name) {
        Some(Json::String(text)) => Ok(text),
        _ => Err(Error::Corrupt(format!("history {name} is not text"))),
    }
}

fn nullable_text(value: &Json, name: &str) -> Result<Option<String>, Error> {
    match value.get(name) {
        Some(Json::Null) => Ok(None),
        Some(Json::String(text)) => Ok(Some(text.clone())),
        _ => Err(Error::Corrupt(format!("history {name} is not text or null"))),
    }
}

fn integer(value: &Json, name: &str) -> Result<u64, Error> {
    match value.get(name) {
        Some(Json::Number(number))
            if number.is_finite()
                && *number >= 0.0
                && *number <= 9_007_199_254_740_991.0
                && number.fract() == 0.0 =>
        {
            Ok(*number as u64)
        }
        _ => Err(Error::Corrupt(format!("history {name} is not a safe unsigned integer"))),
    }
}

fn as_corrupt(error: Error) -> Error {
    Error::Corrupt(error.to_string())
}

pub fn validate_prefix(prefix: &str) -> Result<(), Error> {
    validate_path(prefix)?;
    if prefix.contains('/') || prefix == "history" || prefix.starts_with('.') {
        return Err(Error::Invalid(
            "the file folder must be one visible component other than history".into(),
        ));
    }
    Ok(())
}

pub fn validate_path(path: &str) -> Result<(), Error> {
    if path.is_empty() || path.contains(['\\', '\0']) || path.starts_with('/') {
        return Err(Error::Invalid("file paths must be relative slash-separated paths".into()));
    }
    let mut count = 0;
    for part in path.split('/') {
        count += 1;
        if part.is_empty() || part == "." || part == ".." || part.len() > 255 {
            return Err(Error::Invalid("a file path has an invalid component".into()));
        }
    }
    if count > 256 {
        return Err(Error::Invalid("a file path is nested too deeply".into()));
    }
    Ok(())
}

fn validate_tree<'a>(paths: impl IntoIterator<Item = &'a str>) -> Result<(), Error> {
    let paths = paths.into_iter().collect::<std::collections::BTreeSet<_>>();
    if paths.len() > 1_000_000 {
        return Err(Error::Invalid("too many files".into()));
    }
    for path in &paths {
        for (position, _) in path.match_indices('/') {
            if paths.contains(&path[..position]) {
                return Err(Error::Invalid("a file path is also used as a directory".into()));
            }
        }
    }
    Ok(())
}

pub fn validate_files(files: &Files) -> Result<(), Error> {
    let mut total = 0usize;
    for (path, bytes) in files {
        validate_path(path)?;
        if bytes.len() > MAX_FILE_BYTES {
            return Err(Error::Invalid("a file exceeds the storage size limit".into()));
        }
        total = total.saturating_add(path.len()).saturating_add(bytes.len());
        if total > MAX_TOTAL_BYTES {
            return Err(Error::Invalid("the file tree exceeds the storage size limit".into()));
        }
    }
    validate_tree(files.keys().map(String::as_str))
}

fn validate_hash(hash: &str) -> Result<(), Error> {
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
        return Err(Error::Corrupt("invalid object hash".into()));
    }
    Ok(())
}

fn validate_label(label: Option<&str>) -> Result<(), Error> {
    if label.is_some_and(|label| label.len() > MAX_LABEL_BYTES) {
        return Err(Error::Invalid("revision label is too long".into()));
    }
    Ok(())
}

#[cfg(any(target_vendor = "apple", target_os = "linux"))]
fn digest(bytes: &[u8]) -> String {
    sha256::to_hex(&sha256::sha256(bytes))
}

pub struct Store {
    root: PathBuf,
    head: Revision,
    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    directory: platform::Directory,
}

impl Store {
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn receipt(&self) -> &Revision {
        &self.head
    }

    pub fn create(root: impl AsRef<Path>, prefix: &str, files: &Files, time_ms: u64) -> Result<Self, Error> {
        validate_prefix(prefix)?;
        validate_files(files)?;
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::create(root.as_ref(), prefix, files, None, time_ms)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            let _ = (root, time_ms);
            Err(Error::Unsupported)
        }
    }

    /// Starts a store with a named durable revision in the same commit.
    pub fn create_named(
        root: impl AsRef<Path>,
        prefix: &str,
        files: &Files,
        label: &str,
        time_ms: u64,
    ) -> Result<Self, Error> {
        validate_prefix(prefix)?;
        validate_files(files)?;
        validate_label(Some(label))?;
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::create(root.as_ref(), prefix, files, Some(label), time_ms)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            let _ = (root, time_ms);
            Err(Error::Unsupported)
        }
    }

    pub fn open(root: impl AsRef<Path>) -> Result<Self, Error> {
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::open(root.as_ref())
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            let _ = root;
            Err(Error::Unsupported)
        }
    }

    /// Absence of both history and its creation marker means an ordinary
    /// directory. Existing incomplete, unreadable or corrupt history fails.
    pub fn open_if_present(root: impl AsRef<Path>) -> Result<Option<Self>, Error> {
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::open_if_present(root.as_ref())
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            let _ = root;
            Err(Error::Unsupported)
        }
    }

    pub fn read(&self, revision: Option<&str>) -> Result<Files, Error> {
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::read(self, revision)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            let _ = revision;
            Err(Error::Unsupported)
        }
    }

    pub fn write(
        &mut self,
        expected_revision: &str,
        files: &Files,
        label: Option<&str>,
        time_ms: u64,
    ) -> Result<Revision, Error> {
        validate_files(files)?;
        validate_label(label)?;
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::write(self, expected_revision, files, label, time_ms)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            let _ = (expected_revision, time_ms);
            Err(Error::Unsupported)
        }
    }

    /// Newest first, including unnamed automatic revisions.
    pub fn history(&self) -> Result<Vec<Revision>, Error> {
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::history(self)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            Err(Error::Unsupported)
        }
    }

    /// Reads complete history only if its revision count and stored metadata
    /// fit the caller's limits. No partial history is returned.
    pub fn history_limited(
        &self,
        max_revisions: usize,
        max_metadata_bytes: usize,
    ) -> Result<Vec<Revision>, Error> {
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::history_limited(self, max_revisions, max_metadata_bytes)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            let _ = (max_revisions, max_metadata_bytes);
            Err(Error::Unsupported)
        }
    }

    /// The ordinary current files and the complete committed history.
    /// Interrupted writes and unreferenced objects are excluded.
    pub fn export(&self) -> Result<Files, Error> {
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::export(self)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            Err(Error::Unsupported)
        }
    }

    /// Bounds each read before allocating its bytes, including committed
    /// history metadata. The byte budget includes relative file paths.
    pub fn export_limited(&self, max_bytes: usize, max_entries: usize) -> Result<Files, Error> {
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::export_limited(self, max_bytes, max_entries)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            let _ = (max_bytes, max_entries);
            Err(Error::Unsupported)
        }
    }

    /// Encodes committed source and history one file at a time, with a bounded
    /// ZIP result. Stored input limits and object hash checks remain in force;
    /// the complete uncompressed export is never retained in memory.
    pub fn export_zip_limited(&self, max_bytes: usize, max_entries: usize) -> Result<Vec<u8>, Error> {
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            platform::export_zip_limited(self, max_bytes, max_entries)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            let _ = (max_bytes, max_entries);
            Err(Error::Unsupported)
        }
    }
}
