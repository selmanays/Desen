use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering};

use desen_core::base::json::{self, Json};

use super::{
    Error, Files, Index, MAX_FILE_BYTES, MAX_METADATA_BYTES, Revision, Store, digest, revision_id, sequence,
};

const CREATE_CLAIM: &str = "pending-create.json";

struct Creation {
    head: Revision,
    owned: BTreeSet<String>,
}

impl Creation {
    fn bytes(&self) -> Result<Vec<u8>, Error> {
        let revision =
            json::parse_bytes(&self.head.to_json()).map_err(|error| Error::Invalid(error.to_string()))?;
        let bytes = Json::Object(vec![
            ("version".into(), Json::Number(1.0)),
            ("revision".into(), revision),
            ("owned".into(), Json::Array(self.owned.iter().cloned().map(Json::String).collect())),
        ])
        .to_text()
        .into_bytes();
        if bytes.len() > MAX_METADATA_BYTES {
            return Err(Error::Invalid("creation metadata is too large".into()));
        }
        Ok(bytes)
    }

    fn read(bytes: &[u8]) -> Result<Self, Error> {
        let value = super::parse_metadata(bytes)?;
        super::exact_members(&value, &["version", "revision", "owned"])?;
        if value.get("version") != Some(&Json::Number(1.0)) {
            return Err(Error::Corrupt("unsupported creation claim".into()));
        }
        let head = Revision::from_json(
            &value
                .get("revision")
                .ok_or_else(|| Error::Corrupt("missing initial revision".into()))?
                .to_text()
                .into_bytes(),
        )?;
        if head.id != "r0000000000000001" || head.parent.is_some() {
            return Err(Error::Corrupt("creation claim is not an initial revision".into()));
        }
        let Some(Json::Array(paths)) = value.get("owned") else {
            return Err(Error::Corrupt("creation ownership is not a list".into()));
        };
        let mut owned = BTreeSet::new();
        for value in paths {
            let Json::String(path) = value else {
                return Err(Error::Corrupt("a creation path is not text".into()));
            };
            super::validate_path(path).map_err(super::as_corrupt)?;
            if !owned.insert(path.clone()) {
                return Err(Error::Corrupt("a creation path repeats".into()));
            }
        }
        if owned.len() > 1_000_000 || head.files.keys().any(|path| !owned.contains(path)) {
            return Err(Error::Corrupt("initial revision is outside the creation claim".into()));
        }
        Ok(Self { head, owned })
    }
}

#[cfg(target_vendor = "apple")]
mod flags {
    pub const DIRECTORY: i32 = 0x00100000;
    pub const NOFOLLOW: i32 = 0x00000100;
    pub const CLOEXEC: i32 = 0x01000000;
    pub const NONBLOCK: i32 = 0x00000004;
    pub const CREATE: i32 = 0x00000200;
    pub const EXCLUSIVE: i32 = 0x00000800;
    pub const REMOVE_DIRECTORY: i32 = 0x80;
}

#[cfg(target_os = "linux")]
mod flags {
    pub const DIRECTORY: i32 = 0x00010000;
    pub const NOFOLLOW: i32 = 0x00020000;
    pub const CLOEXEC: i32 = 0x00080000;
    pub const NONBLOCK: i32 = 0x00000800;
    pub const CREATE: i32 = 0x00000040;
    pub const EXCLUSIVE: i32 = 0x00000080;
    pub const REMOVE_DIRECTORY: i32 = 0x200;
}

#[repr(C)]
struct DirectoryStream {
    _private: [u8; 0],
}

#[cfg(target_vendor = "apple")]
#[repr(C)]
struct DirectoryEntry {
    inode: u64,
    seek_offset: u64,
    record_length: u16,
    name_length: u16,
    kind: u8,
    name: [std::ffi::c_char; 1024],
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct DirectoryEntry {
    inode: u64,
    seek_offset: i64,
    record_length: u16,
    kind: u8,
    name: [std::ffi::c_char; 256],
}

unsafe extern "C" {
    fn openat(fd: i32, path: *const std::ffi::c_char, flags: i32, ...) -> i32;
    fn mkdirat(fd: i32, path: *const std::ffi::c_char, mode: u32) -> i32;
    fn renameat(from_fd: i32, from: *const std::ffi::c_char, to_fd: i32, to: *const std::ffi::c_char) -> i32;
    fn unlinkat(fd: i32, path: *const std::ffi::c_char, flags: i32) -> i32;
    fn flock(fd: i32, operation: i32) -> i32;
    #[cfg_attr(all(target_os = "macos", target_arch = "x86_64"), link_name = "fdopendir$INODE64")]
    fn fdopendir(fd: i32) -> *mut DirectoryStream;
    #[cfg_attr(all(target_os = "macos", target_arch = "x86_64"), link_name = "readdir$INODE64")]
    fn readdir(stream: *mut DirectoryStream) -> *mut DirectoryEntry;
    fn closedir(stream: *mut DirectoryStream) -> i32;
    #[cfg(target_vendor = "apple")]
    fn __error() -> *mut i32;
    #[cfg(target_os = "linux")]
    fn __errno_location() -> *mut i32;
}

fn name(name: &OsStr) -> Result<CString, Error> {
    CString::new(name.as_bytes()).map_err(|_| Error::Invalid("a file name contains NUL".into()))
}

pub(super) struct Directory(File);

impl Directory {
    fn open(path: &Path) -> Result<Self, Error> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(flags::DIRECTORY | flags::NOFOLLOW | flags::CLOEXEC)
            .open(path)?;
        Ok(Self(file))
    }

    fn entry(&self, part: &OsStr, directory: bool) -> Result<File, Error> {
        let part = name(part)?;
        let flags =
            flags::NOFOLLOW | flags::CLOEXEC | flags::NONBLOCK | if directory { flags::DIRECTORY } else { 0 };
        // SAFETY: the descriptor is owned and live, and part is terminated.
        let fd = unsafe { openat(self.0.as_raw_fd(), part.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        // SAFETY: openat returned a new descriptor, closed by this File.
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    fn child(&self, part: &str, create: bool) -> Result<Self, Error> {
        match self.entry(OsStr::new(part), true) {
            Ok(file) => {
                if !self.names()?.iter().any(|name| name == OsStr::new(part)) {
                    return Err(Error::Invalid(
                        "the filesystem cannot represent a folder name exactly".into(),
                    ));
                }
                Ok(Self(file))
            }
            Err(Error::Io(error)) if create && error.kind() == io::ErrorKind::NotFound => {
                let part_c = name(OsStr::new(part))?;
                // SAFETY: the name is terminated and the parent stays open.
                if unsafe { mkdirat(self.0.as_raw_fd(), part_c.as_ptr(), 0o700) } < 0 {
                    let error = io::Error::last_os_error();
                    if error.kind() != io::ErrorKind::AlreadyExists {
                        return Err(error.into());
                    }
                }
                self.0.sync_all()?;
                Ok(Self(self.entry(OsStr::new(part), true)?))
            }
            Err(error) => Err(error),
        }
    }

    fn read(&self, part: &str, limit: usize) -> Result<Vec<u8>, Error> {
        self.read_bounded(part, limit, limit, false)
    }

    fn read_limited(&self, part: &str, file_limit: usize, budget: usize) -> Result<Vec<u8>, Error> {
        self.read_bounded(part, file_limit, budget, true)
    }

    fn read_bounded(
        &self,
        part: &str,
        file_limit: usize,
        budget: usize,
        limited: bool,
    ) -> Result<Vec<u8>, Error> {
        let file = self.entry(OsStr::new(part), false)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(Error::Corrupt("a stored entry is not a regular file".into()));
        }
        if metadata.len() > file_limit as u64 {
            return Err(Error::Corrupt("a stored entry exceeds its size limit".into()));
        }
        if metadata.len() > budget as u64 {
            return Err(Error::Limit);
        }
        let limit = file_limit.min(budget);
        let mut bytes = Vec::new();
        file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > limit {
            if limited && budget < file_limit {
                return Err(Error::Limit);
            }
            return Err(Error::Corrupt("a stored entry grew beyond its size limit".into()));
        }
        Ok(bytes)
    }

    fn maybe_read(&self, part: &str, limit: usize) -> Result<Option<Vec<u8>>, Error> {
        match self.read(part, limit) {
            Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            result => result.map(Some),
        }
    }

    fn maybe_read_exact(&self, part: &str, limit: usize) -> Result<Option<Vec<u8>>, Error> {
        let bytes = self.maybe_read(part, limit)?;
        if bytes.is_some() && !self.names()?.iter().any(|name| name == OsStr::new(part)) {
            return Err(Error::Invalid("the filesystem cannot represent a file name exactly".into()));
        }
        Ok(bytes)
    }

    fn create_file(&self, part: &str, bytes: &[u8]) -> Result<(), Error> {
        let part = name(OsStr::new(part))?;
        // SAFETY: the name is terminated; O_CREAT requires a mode argument.
        let fd = unsafe {
            openat(
                self.0.as_raw_fd(),
                part.as_ptr(),
                1 | flags::CREATE | flags::EXCLUSIVE | flags::NOFOLLOW | flags::CLOEXEC,
                0o600u32,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        // SAFETY: the descriptor is newly created and owned here.
        let mut file = unsafe { File::from_raw_fd(fd) };
        file.write_all(bytes)?;
        file.sync_all()?;
        self.0.sync_all()?;
        Ok(())
    }

    fn replace(&self, part: &str, bytes: &[u8], staging: &Directory) -> Result<(), Error> {
        static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);
        // Existing links, directories and other special entries are errors.
        self.maybe_read(part, MAX_METADATA_BYTES.max(MAX_FILE_BYTES))?;
        let temporary =
            format!("pending-write-{}-{}", std::process::id(), NEXT_TEMP.fetch_add(1, Ordering::Relaxed));
        staging.create_file(&temporary, bytes)?;
        let from = name(OsStr::new(&temporary))?;
        let to = name(OsStr::new(part))?;
        // SAFETY: both names and anchored parent descriptors stay live.
        let result =
            unsafe { renameat(staging.0.as_raw_fd(), from.as_ptr(), self.0.as_raw_fd(), to.as_ptr()) };
        if result < 0 {
            let error = io::Error::last_os_error();
            let _ = staging.remove(&temporary, false);
            return Err(error.into());
        }
        self.0.sync_all()?;
        staging.0.sync_all()?;
        Ok(())
    }

    fn remove(&self, part: &str, directory: bool) -> Result<(), Error> {
        let part = name(OsStr::new(part))?;
        // SAFETY: unlinkat never follows the last component; parents are anchored.
        let result = unsafe {
            unlinkat(self.0.as_raw_fd(), part.as_ptr(), if directory { flags::REMOVE_DIRECTORY } else { 0 })
        };
        if result < 0 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::NotFound {
                return Err(error.into());
            }
        }
        self.0.sync_all()?;
        Ok(())
    }

    fn names(&self) -> Result<Vec<OsString>, Error> {
        // A new open description keeps the directory cursor independent.
        let fd = self.entry(OsStr::new("."), true)?.into_raw_fd();
        // SAFETY: fdopendir takes ownership on success, not on failure.
        let raw = unsafe { fdopendir(fd) };
        let Some(stream) = NonNull::new(raw) else {
            let error = io::Error::last_os_error();
            // SAFETY: failed fdopendir left ownership of fd here.
            drop(unsafe { File::from_raw_fd(fd) });
            return Err(error.into());
        };
        struct Stream(NonNull<DirectoryStream>);
        impl Drop for Stream {
            fn drop(&mut self) {
                // SAFETY: this stream is owned here and closed once.
                unsafe {
                    closedir(self.0.as_ptr());
                }
            }
        }
        let stream = Stream(stream);
        let mut names = Vec::new();
        loop {
            // SAFETY: errno is thread-local and the stream owns each entry.
            let entry = unsafe {
                #[cfg(target_vendor = "apple")]
                {
                    *__error() = 0;
                }
                #[cfg(target_os = "linux")]
                {
                    *__errno_location() = 0;
                }
                readdir(stream.0.as_ptr())
            };
            if entry.is_null() {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(0) {
                    return Err(error.into());
                }
                break;
            }
            // SAFETY: dirent.name is terminated and copied before readdir.
            let bytes = unsafe { CStr::from_ptr(std::ptr::addr_of!((*entry).name).cast()) }.to_bytes();
            if bytes != b"." && bytes != b".." {
                names.push(OsStr::from_bytes(bytes).to_owned());
            }
            if names.len() > 1_000_000 {
                return Err(Error::Corrupt("too many directory entries".into()));
            }
        }
        names.sort();
        Ok(names)
    }

    fn lock(&self) -> Result<Lock, Error> {
        let file = self.0.try_clone()?;
        // SAFETY: the descriptor is live; flock's constants are POSIX BSD values.
        if unsafe { flock(file.as_raw_fd(), 2) } < 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Lock(file))
    }
}

pub(super) struct Lock(File);
impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: the lock's owned descriptor stays live through unlocking.
        unsafe {
            flock(self.0.as_raw_fd(), 8);
        }
    }
}

pub(super) fn lock_directory(root: &Path, path: &str) -> Result<Lock, Error> {
    let mut directory = Directory::open(root)?;
    for part in path.split('/') {
        directory = directory.child(part, true)?;
    }
    directory.lock()
}

pub(super) fn create(
    root: &Path,
    prefix: &str,
    files: &Files,
    label: Option<&str>,
    time_ms: u64,
) -> Result<Store, Error> {
    let head = make_revision(prefix, None, 1, files, label, time_ms)?;
    let directory = Directory::open(root)?;
    let _lock = directory.lock()?;
    let existing =
        directory.names()?.into_iter().filter(|name| !name.as_bytes().starts_with(b".")).collect::<Vec<_>>();
    let previous = if existing.is_empty() {
        None
    } else {
        let bytes = directory.maybe_read(CREATE_CLAIM, MAX_METADATA_BYTES)?.ok_or(Error::NonEmpty)?;
        let claim = Creation::read(&bytes)?;
        if claim.head.prefix != prefix
            || existing.iter().any(|name| {
                name != OsStr::new(CREATE_CLAIM)
                    && name != OsStr::new("history")
                    && name != OsStr::new(prefix)
            })
        {
            return Err(Error::NonEmpty);
        }
        Some(claim)
    };
    let mut owned = previous.as_ref().map(|claim| claim.owned.clone()).unwrap_or_default();
    owned.extend(head.files.keys().cloned());
    let claim = Creation { head, owned };
    if previous.is_none() {
        directory.create_file(CREATE_CLAIM, &claim.bytes()?)?;
    }
    let history = directory.child("history", true)?;
    if let Some(bytes) = history.maybe_read("index.json", MAX_METADATA_BYTES)? {
        let index = Index::from_json(&bytes)?;
        let committed = read_revision(&history, &index.head, &index.prefix)?;
        if index.sequence != 1
            || committed.prefix != prefix
            || committed.files != claim.head.files
            || committed.label != claim.head.label
        {
            return Err(Error::NonEmpty);
        }
        recover(&directory, &history, &committed)?;
        let _ = directory.remove(CREATE_CLAIM, false);
        return Ok(Store { root: root.to_owned(), head: committed, directory });
    }
    if previous.is_some() {
        directory.replace(CREATE_CLAIM, &claim.bytes()?, &history)?;
    }
    history.child("objects", true)?;
    history.child("revisions", true)?;
    let owned = claim.owned.iter().cloned().map(|path| (path, String::new())).collect();
    commit(&directory, &history, &claim.head, &owned, files)?;
    let _ = directory.remove(CREATE_CLAIM, false);
    Ok(Store { root: root.to_owned(), head: claim.head, directory })
}

pub(super) fn open(root: &Path) -> Result<Store, Error> {
    let directory = Directory::open(root)?;
    let _lock = directory.lock()?;
    let history = directory.child("history", false)?;
    let index = read_index(&history)?;
    open_committed(root, directory, history, index)
}

pub(super) fn open_if_present(root: &Path) -> Result<Option<Store>, Error> {
    let directory = Directory::open(root)?;
    let _lock = directory.lock()?;
    let history = match directory.child("history", false) {
        Ok(history) => history,
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
            if directory.maybe_read(CREATE_CLAIM, MAX_METADATA_BYTES)?.is_some() {
                return Err(Error::Corrupt("a file store has no committed history index".into()));
            }
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let bytes = history
        .maybe_read("index.json", MAX_METADATA_BYTES)?
        .ok_or_else(|| Error::Corrupt("a file store has no committed history index".into()))?;
    let index = Index::from_json(&bytes)?;
    open_committed(root, directory, history, index).map(Some)
}

fn open_committed(
    root: &Path,
    directory: Directory,
    history: Directory,
    index: Index,
) -> Result<Store, Error> {
    let head = read_revision(&history, &index.head, &index.prefix)?;
    recover(&directory, &history, &head)?;
    if let Some(bytes) = directory.maybe_read(CREATE_CLAIM, MAX_METADATA_BYTES)? {
        let claim = Creation::read(&bytes)?;
        if claim.head.prefix != head.prefix
            || read_revision(&history, &claim.head.id, &head.prefix)? != claim.head
        {
            return Err(Error::Corrupt("creation claim does not match committed history".into()));
        }
        let _ = directory.remove(CREATE_CLAIM, false);
    }
    Ok(Store { root: root.to_owned(), head, directory })
}

fn read_index(history: &Directory) -> Result<Index, Error> {
    Index::from_json(&history.read("index.json", MAX_METADATA_BYTES)?)
}

fn read_revision(history: &Directory, id: &str, prefix: &str) -> Result<Revision, Error> {
    sequence(id)?;
    let revisions = history.child("revisions", false)?;
    revision_from_bytes(&revisions.read(&format!("{id}.json"), MAX_METADATA_BYTES)?, id, prefix)
}

fn revision_from_bytes(bytes: &[u8], id: &str, prefix: &str) -> Result<Revision, Error> {
    let revision = Revision::from_json(bytes)?;
    if revision.id != id || revision.prefix != prefix {
        return Err(Error::Corrupt("revision does not match the history index".into()));
    }
    Ok(revision)
}

fn read_files(history: &Directory, revision: &Revision) -> Result<Files, Error> {
    let objects = history.child("objects", false)?;
    let mut files = Files::new();
    for (path, hash) in &revision.files {
        let bytes = objects.read(hash, MAX_FILE_BYTES)?;
        if digest(&bytes) != *hash {
            return Err(Error::Corrupt(format!("object {hash} failed its hash check")));
        }
        files.insert(path.clone(), bytes);
    }
    super::validate_files(&files).map_err(super::as_corrupt)?;
    Ok(files)
}

pub(super) fn read(store: &Store, requested: Option<&str>) -> Result<Files, Error> {
    let _lock = store.directory.lock()?;
    let history = store.directory.child("history", false)?;
    let index = read_index(&history)?;
    let mut current = read_revision(&history, &index.head, &index.prefix)?;
    if let Some(id) = requested {
        sequence(id)?;
        while current.id != id {
            let Some(parent) = &current.parent else {
                return Err(Error::Invalid("the revision is not in this history".into()));
            };
            current = read_revision(&history, parent, &index.prefix)?;
        }
    }
    read_files(&history, &current)
}

pub(super) fn write(
    store: &mut Store,
    expected: &str,
    files: &Files,
    label: Option<&str>,
    time_ms: u64,
) -> Result<Revision, Error> {
    let _lock = store.directory.lock()?;
    let history = store.directory.child("history", false)?;
    let index = read_index(&history)?;
    if expected != index.head {
        return Err(Error::Conflict { expected: expected.into(), actual: index.head });
    }
    let previous = read_revision(&history, &index.head, &index.prefix)?;
    recover(&store.directory, &history, &previous)?;
    let head = make_revision(&index.prefix, Some(&previous.id), index.sequence + 1, files, label, time_ms)?;
    if head.files == previous.files && label.is_none() {
        store.head = previous.clone();
        return Ok(previous);
    }
    commit(&store.directory, &history, &head, &previous.files, files)?;
    store.head = head.clone();
    Ok(head)
}

fn make_revision(
    prefix: &str,
    parent: Option<&str>,
    number: u64,
    files: &Files,
    label: Option<&str>,
    time_ms: u64,
) -> Result<Revision, Error> {
    if time_ms > 9_007_199_254_740_991 {
        return Err(Error::Invalid("revision time is not a safe integer".into()));
    }
    let revision = Revision {
        id: revision_id(number)?,
        parent: parent.map(str::to_owned),
        time_ms,
        label: label.map(str::to_owned),
        prefix: prefix.into(),
        files: files.iter().map(|(path, bytes)| (path.clone(), digest(bytes))).collect(),
    };
    if revision.to_json().len() > MAX_METADATA_BYTES {
        return Err(Error::Invalid("revision metadata is too large".into()));
    }
    Ok(revision)
}

fn commit(
    root: &Directory,
    history: &Directory,
    revision: &Revision,
    previous: &BTreeMap<String, String>,
    files: &Files,
) -> Result<(), Error> {
    let objects = history.child("objects", false)?;
    for (path, bytes) in files {
        let Some(hash) = revision.files.get(path) else {
            return Err(Error::Invalid("missing object reference".into()));
        };
        match objects.maybe_read(hash, MAX_FILE_BYTES)? {
            Some(existing) if existing != *bytes => {
                return Err(Error::Corrupt("an existing object failed its hash check".into()));
            }
            Some(_) => {}
            None => objects.replace(hash, bytes, history)?,
        }
    }
    let revisions = history.child("revisions", false)?;
    revisions.replace(&format!("{}.json", revision.id), &revision.to_json(), history)?;
    history.replace("pending.json", &revision.to_json(), history)?;
    let mut owned = previous.clone();
    owned.extend(revision.files.clone());
    materialize(root, history, &revision.prefix, &owned, files)?;
    let index = Index {
        prefix: revision.prefix.clone(),
        head: revision.id.clone(),
        sequence: sequence(&revision.id)?,
    };
    history.replace("index.json", &index.to_json(), history)?;
    // The index already committed. Cleanup failure does not undo that fact;
    // opening the store reconciles this journal with the authoritative head.
    let _ = history.remove("pending.json", false);
    Ok(())
}

fn recover(root: &Directory, history: &Directory, current: &Revision) -> Result<(), Error> {
    let files = read_files(history, current)?;
    let mut owned = current.files.clone();
    if let Some(bytes) = history.maybe_read("pending.json", MAX_METADATA_BYTES)? {
        let pending = Revision::from_json(&bytes)?;
        if pending.prefix != current.prefix
            || (pending.id != current.id && pending.parent.as_deref() != Some(&current.id))
        {
            return Err(Error::Corrupt("pending write is not based on the committed revision".into()));
        }
        let stored = read_revision(history, &pending.id, &current.prefix)?;
        if stored != pending {
            return Err(Error::Corrupt("pending write does not match its revision".into()));
        }
        owned.extend(pending.files);
    }
    materialize(root, history, &current.prefix, &owned, &files)?;
    history.remove("pending.json", false)?;
    Ok(())
}

fn parent(root: &Directory, path: &str, create: bool) -> Result<(Directory, String), Error> {
    let mut parts = path.split('/').collect::<Vec<_>>();
    let Some(name) = parts.pop() else {
        return Err(Error::Invalid("empty file path".into()));
    };
    let mut directory = Directory(root.0.try_clone()?);
    for part in parts {
        directory = directory.child(part, create)?;
    }
    Ok((directory, name.to_owned()))
}

struct Tree {
    files: BTreeSet<String>,
    directories: BTreeSet<String>,
    preserved: BTreeSet<String>,
}

fn tree(root: &Directory) -> Result<Tree, Error> {
    let mut pending = vec![(String::new(), Directory(root.0.try_clone()?))];
    let mut files = BTreeSet::new();
    let mut directories = BTreeSet::new();
    let mut preserved = BTreeSet::new();
    while let Some((path, directory)) = pending.pop() {
        for name in directory.names()? {
            if name.as_bytes().starts_with(b".") {
                if !path.is_empty() {
                    preserved.insert(path.clone());
                    for (position, _) in path.match_indices('/') {
                        preserved.insert(path[..position].to_owned());
                    }
                }
                continue;
            }
            let file = directory.entry(&name, false)?;
            let part =
                name.to_str().ok_or_else(|| Error::Corrupt("a stored file path is not UTF-8".into()))?;
            let path = if path.is_empty() { part.to_owned() } else { format!("{path}/{part}") };
            super::validate_path(&path).map_err(super::as_corrupt)?;
            let metadata = file.metadata()?;
            if metadata.is_dir() {
                directories.insert(path.clone());
                pending.push((path, Directory(file)));
            } else if metadata.is_file() {
                files.insert(path);
            } else {
                return Err(Error::Corrupt("a working entry is not a regular file or directory".into()));
            }
            if files.len() + directories.len() > 1_000_000 {
                return Err(Error::Corrupt("too many working entries".into()));
            }
        }
    }
    Ok(Tree { files, directories, preserved })
}

fn materialize(
    root: &Directory,
    history: &Directory,
    prefix: &str,
    owned: &BTreeMap<String, String>,
    files: &Files,
) -> Result<(), Error> {
    let working = root.child(prefix, true)?;
    let Tree { files: actual_files, directories: actual_directories, preserved } = tree(&working)?;
    let mut owned_directories = BTreeSet::new();
    for path in owned.keys() {
        for (position, _) in path.match_indices('/') {
            owned_directories.insert(path[..position].to_owned());
        }
    }
    if actual_files.iter().any(|path| !owned.contains_key(path))
        || actual_directories
            .iter()
            .any(|path| !owned_directories.contains(path) && !preserved.contains(path))
    {
        return Err(Error::Invalid(
            "the working folder contains files or directories outside this history".into(),
        ));
    }
    for path in actual_files.iter().filter(|path| !files.contains_key(*path)) {
        let (directory, name) = parent(&working, path, false)?;
        directory.remove(&name, false)?;
    }
    let mut remove_directories = actual_directories.into_iter().collect::<Vec<_>>();
    remove_directories.sort_by_key(|path| std::cmp::Reverse(path.matches('/').count()));
    for path in remove_directories {
        if preserved.contains(&path) || files.keys().any(|file| file.starts_with(&format!("{path}/"))) {
            continue;
        }
        let (directory, name) = parent(&working, &path, false)?;
        directory.remove(&name, true)?;
    }
    for (path, bytes) in files {
        let (directory, name) = parent(&working, path, true)?;
        let present = if actual_files.contains(path) {
            directory.maybe_read(&name, MAX_FILE_BYTES)?
        } else {
            directory.maybe_read_exact(&name, MAX_FILE_BYTES)?
        };
        if present.as_deref() != Some(bytes.as_slice()) {
            directory.replace(&name, bytes, history)?;
        }
    }
    working.0.sync_all()?;
    Ok(())
}

pub(super) fn history(store: &Store) -> Result<Vec<Revision>, Error> {
    let _lock = store.directory.lock()?;
    let directory = store.directory.child("history", false)?;
    let index = read_index(&directory)?;
    history_from(&directory, &index)
}

pub(super) fn history_limited(
    store: &Store,
    max_revisions: usize,
    max_metadata_bytes: usize,
) -> Result<Vec<Revision>, Error> {
    let _lock = store.directory.lock()?;
    let directory = store.directory.child("history", false)?;
    let index_bytes = directory.read_limited("index.json", MAX_METADATA_BYTES, max_metadata_bytes)?;
    let index = Index::from_json(&index_bytes)?;
    let mut remaining = max_metadata_bytes - index_bytes.len();
    let revisions = directory.child("revisions", false)?;
    let mut result = Vec::new();
    let mut id = Some(index.head);
    while let Some(current) = id {
        if result.len() >= max_revisions {
            return Err(Error::Limit);
        }
        sequence(&current)?;
        let bytes = revisions.read_limited(&format!("{current}.json"), MAX_METADATA_BYTES, remaining)?;
        remaining -= bytes.len();
        let revision = revision_from_bytes(&bytes, &current, &index.prefix)?;
        id = revision.parent.clone();
        result.push(revision);
    }
    Ok(result)
}

fn history_from(directory: &Directory, index: &Index) -> Result<Vec<Revision>, Error> {
    let mut result = Vec::new();
    let mut id = Some(index.head.clone());
    while let Some(current) = id {
        let revision = read_revision(directory, &current, &index.prefix)?;
        id = revision.parent.clone();
        result.push(revision);
    }
    Ok(result)
}

pub(super) fn export(store: &Store) -> Result<Files, Error> {
    export_limited(store, super::MAX_TOTAL_BYTES, 1_000_000)
}

struct ExportBudget {
    bytes: usize,
    entries: usize,
}

impl ExportBudget {
    fn read(
        &mut self,
        path: &str,
        directory: &Directory,
        name: &str,
        file_limit: usize,
    ) -> Result<Vec<u8>, Error> {
        if self.entries == 0 || path.len() > self.bytes {
            return Err(Error::Limit);
        }
        let bytes = directory.read_limited(name, file_limit, self.bytes - path.len())?;
        self.bytes -= path.len() + bytes.len();
        self.entries -= 1;
        Ok(bytes)
    }
}

pub(super) fn export_limited(store: &Store, max_bytes: usize, max_entries: usize) -> Result<Files, Error> {
    let _lock = store.directory.lock()?;
    let directory = store.directory.child("history", false)?;
    let mut budget =
        ExportBudget { bytes: max_bytes.min(super::MAX_TOTAL_BYTES), entries: max_entries.min(1_000_000) };
    let index_bytes = budget.read("history/index.json", &directory, "index.json", MAX_METADATA_BYTES)?;
    let index = Index::from_json(&index_bytes)?;
    let mut export = Files::new();
    export.insert("history/index.json".into(), index_bytes);
    let revisions = directory.child("revisions", false)?;
    let objects = directory.child("objects", false)?;
    let mut id = Some(index.head.clone());
    while let Some(current) = id {
        sequence(&current)?;
        let path = format!("history/revisions/{current}.json");
        let bytes = budget.read(&path, &revisions, &format!("{current}.json"), MAX_METADATA_BYTES)?;
        let revision = revision_from_bytes(&bytes, &current, &index.prefix)?;
        export.insert(path, bytes);
        if current == index.head {
            for (path, hash) in &revision.files {
                let path = format!("{}/{path}", index.prefix);
                let bytes = budget.read(&path, &objects, hash, MAX_FILE_BYTES)?;
                if digest(&bytes) != *hash {
                    return Err(Error::Corrupt(format!("object {hash} failed its hash check")));
                }
                export.insert(path, bytes);
            }
        }
        for hash in revision.files.values() {
            let path = format!("history/objects/{hash}");
            if export.contains_key(&path) {
                continue;
            }
            let bytes = budget.read(&path, &objects, hash, MAX_FILE_BYTES)?;
            if digest(&bytes) != *hash {
                return Err(Error::Corrupt(format!("object {hash} failed its hash check")));
            }
            export.insert(path, bytes);
        }
        id = revision.parent;
    }
    super::validate_files(&export)?;
    Ok(export)
}

pub(super) fn export_zip_limited(
    store: &Store,
    max_bytes: usize,
    max_entries: usize,
) -> Result<Vec<u8>, Error> {
    let _lock = store.directory.lock()?;
    let directory = store.directory.child("history", false)?;
    let mut budget = ExportBudget { bytes: super::MAX_TOTAL_BYTES, entries: max_entries.min(1_000_000) };
    let mut archive = super::zip::Encoder::new(max_bytes, max_entries)?;
    let index_bytes = budget.read("history/index.json", &directory, "index.json", MAX_METADATA_BYTES)?;
    let index = Index::from_json(&index_bytes)?;
    archive.add("history/index.json", &index_bytes)?;
    drop(index_bytes);
    let revisions = directory.child("revisions", false)?;
    let objects = directory.child("objects", false)?;
    let mut seen_objects = BTreeSet::new();
    let mut id = Some(index.head.clone());
    while let Some(current) = id {
        sequence(&current)?;
        let name = format!("{current}.json");
        let path = format!("history/revisions/{name}");
        let bytes = budget.read(&path, &revisions, &name, MAX_METADATA_BYTES)?;
        let revision = revision_from_bytes(&bytes, &current, &index.prefix)?;
        archive.add(&path, &bytes)?;
        drop(bytes);
        if current == index.head {
            for (path, hash) in &revision.files {
                let path = format!("{}/{path}", index.prefix);
                let bytes = budget.read(&path, &objects, hash, MAX_FILE_BYTES)?;
                if digest(&bytes) != *hash {
                    return Err(Error::Corrupt(format!("object {hash} failed its hash check")));
                }
                archive.add(&path, &bytes)?;
            }
        }
        for hash in revision.files.values() {
            if !seen_objects.insert(hash.clone()) {
                continue;
            }
            let path = format!("history/objects/{hash}");
            let bytes = budget.read(&path, &objects, hash, MAX_FILE_BYTES)?;
            if digest(&bytes) != *hash {
                return Err(Error::Corrupt(format!("object {hash} failed its hash check")));
            }
            archive.add(&path, &bytes)?;
        }
        id = revision.parent;
    }
    archive.finish()
}
