//! Files the user gives the app, pasted today (09 §5.6): each crosses the
//! boundary as a `File` whose opaque reference the shell keeps for the
//! app's run, with its bytes when it is small enough.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::sync::Arc;
use std::time::SystemTime;

use desen_core::unicode::nfc;
use std::path::{Path, PathBuf};

use desen_frame::File;

use crate::Problem;

/// RESPONSE_SIZE (07 §16): larger files cross without their bytes.
pub const RESPONSE_SIZE: u64 = 16_777_216;

/// The type of a file whose type is unknown.
pub const UNKNOWN_TYPE: &str = "application/octet-stream";

#[cfg(target_vendor = "apple")]
pub use crate::platform::directory::Directory;

/// The files given so far, by reference. A reference stays valid while
/// the package runs (09 §5.6 item 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    next: u64,
    paths: BTreeMap<u64, PathBuf>,
    held: BTreeMap<u64, Grant>,
}

impl Default for Files {
    fn default() -> Self {
        Files::new()
    }
}

impl Files {
    pub fn new() -> Self {
        Files { next: 1, paths: BTreeMap::new(), held: BTreeMap::new() }
    }

    /// Immutable bytes from an owned file-store capability. Their new
    /// reference shares the registry with picker and clipboard files.
    pub fn content(&mut self, file: &File) -> File {
        self.insert(&file.name, None, Some(file.mime_type.clone()), file.size, file.bytes.clone(), None)
    }

    /// The `File` of the regular file at `path`, whose MIME type the
    /// platform says is `mime`; a new reference each time.
    pub fn record(&mut self, path: &Path, mime: Option<String>) -> Result<File, Problem> {
        let fail = |e: std::io::Error| Problem(format!("cannot read {}: {e}", path.display()));
        let opened = fs::File::open(path).map_err(fail)?;
        let metadata = opened.metadata().map_err(fail)?;
        if !metadata.is_file() {
            return Err(Problem(format!("{} is not a file", path.display())));
        }
        let size = metadata.len();
        let modified = metadata.modified().map_err(fail)?;
        let bytes = if size <= RESPONSE_SIZE {
            let mut bytes = Vec::new();
            (&opened).take(RESPONSE_SIZE + 1).read_to_end(&mut bytes).map_err(fail)?;
            if bytes.len() as u64 != size || !same_file(&opened, size, modified).map_err(fail)? {
                return Err(Problem("the selected file changed while it was read".into()));
            }
            Some(bytes)
        } else {
            None
        };
        let disk = bytes.is_none().then(|| Disk { file: Arc::new(opened), size, modified });
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(self.insert(&name, Some(path.to_path_buf()), mime, size, bytes, disk))
    }

    fn insert(
        &mut self,
        name: &str,
        path: Option<PathBuf>,
        mime: Option<String>,
        size: u64,
        bytes: Option<Vec<u8>>,
        disk: Option<Disk>,
    ) -> File {
        let reference = self.next;
        self.next += 1;
        if let Some(path) = path {
            self.paths.insert(reference, path);
        }
        let name = nfc(name);
        let mime_type = nfc(&mime.filter(|m| !m.is_empty()).unwrap_or_else(|| UNKNOWN_TYPE.into()));
        let source = match &bytes {
            Some(bytes) if bytes.len() as u64 == size => Source::Bytes(Arc::new(bytes.clone())),
            _ => disk.map_or(Source::Unavailable, Source::Disk),
        };
        self.held.insert(reference, Grant { name: name.clone(), mime_type: mime_type.clone(), size, source });
        File { reference, name, mime_type, size, bytes }
    }

    /// Resolves only a reference actually granted to this host. The
    /// multipart frame cannot choose a path, change metadata or turn
    /// missing bytes into an empty file. The reader owns its grant, so a
    /// transport can outlive the current registry borrow.
    pub fn reader(&self, file: &File) -> Result<GrantReader, Problem> {
        let grant = self
            .held
            .get(&file.reference)
            .ok_or_else(|| Problem("the file reference is not held by this host".into()))?;
        if grant.name != file.name || grant.mime_type != file.mime_type || grant.size != file.size {
            return Err(Problem("the file reference metadata does not match its grant".into()));
        }
        if matches!(grant.source, Source::Unavailable) {
            return Err(Problem("the host has no bytes or open file for this reference".into()));
        }
        Ok(GrantReader { source: grant.source.clone(), offset: 0 })
    }

    /// The file a reference stands for.
    pub fn path(&self, reference: u64) -> Option<&Path> {
        self.paths.get(&reference).map(PathBuf::as_path)
    }

    /// A directory reply keeps every file's bytes. A file that grew while
    /// reading still fails the whole reply instead of losing its content.
    #[cfg(target_vendor = "apple")]
    pub fn directory_records(
        &mut self,
        directory: &Directory,
        paths: &[(String, PathBuf, Option<String>)],
    ) -> Result<Vec<(String, File)>, Problem> {
        let mut bytes = 0u64;
        let mut records = Vec::with_capacity(paths.len());
        for (relative, path, mime) in paths {
            bytes = bytes.saturating_add(relative.len() as u64);
            if bytes > RESPONSE_SIZE {
                return Err(Problem(format!("the selected directory is larger than {RESPONSE_SIZE} bytes")));
            }
            let content = directory.read(path, RESPONSE_SIZE - bytes)?;
            bytes += content.len() as u64;
            let original = directory.path().join(path);
            let name =
                original.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let file =
                self.insert(&name, Some(original), mime.clone(), content.len() as u64, Some(content), None);
            records.push((relative.clone(), file));
        }
        Ok(records)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Grant {
    name: String,
    mime_type: String,
    size: u64,
    source: Source,
}

#[derive(Clone)]
struct Disk {
    file: Arc<fs::File>,
    size: u64,
    modified: SystemTime,
}
impl std::fmt::Debug for Disk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiskGrant").field("size", &self.size).finish_non_exhaustive()
    }
}
impl PartialEq for Disk {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.file, &other.file) && self.size == other.size && self.modified == other.modified
    }
}
impl Eq for Disk {}

#[derive(Clone, PartialEq, Eq)]
enum Source {
    Bytes(Arc<Vec<u8>>),
    Disk(Disk),
    Unavailable,
}
impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bytes(bytes) => f.debug_struct("Bytes").field("size", &bytes.len()).finish(),
            Self::Disk(disk) => std::fmt::Debug::fmt(disk, f),
            Self::Unavailable => f.write_str("Unavailable"),
        }
    }
}

fn same_file(file: &fs::File, size: u64, modified: SystemTime) -> io::Result<bool> {
    let metadata = file.metadata()?;
    Ok(metadata.len() == size && metadata.modified()? == modified)
}

/// Independent positioned reads of the immutable granted source. Two
/// concurrent uploads of one file never share a seek cursor.
#[derive(Debug, Clone)]
pub struct GrantReader {
    source: Source,
    offset: u64,
}
impl GrantReader {
    /// Takes ownership of actual immutable content without inventing a
    /// picker/reference identity or copying its complete byte buffer.
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self { source: Source::Bytes(Arc::new(bytes)), offset: 0 }
    }

    /// Takes an already host-owned regular file descriptor. It grants no
    /// path or Core File reference and never materializes the full file.
    pub fn from_open_file(file: fs::File) -> io::Result<(Self, u64)> {
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::other("media source is not a regular file"));
        }
        let size = metadata.len();
        let modified = metadata.modified()?;
        Ok((Self { source: Source::Disk(Disk { file: Arc::new(file), size, modified }), offset: 0 }, size))
    }

    /// A bounded positioned read of the same immutable source grant. The
    /// caller's cursor and other active decoder/upload cursors stay independent.
    pub fn read_at(&self, offset: u64, buffer: &mut [u8]) -> io::Result<usize> {
        let size = match &self.source {
            Source::Bytes(bytes) => bytes.len() as u64,
            Source::Disk(disk) => disk.size,
            Source::Unavailable => return Err(io::Error::other("file content is unavailable")),
        };
        if offset > size {
            return Err(io::Error::other("file offset beyond grant"));
        }
        let mut reader = Self { source: self.source.clone(), offset };
        reader.read(buffer)
    }
}
impl Read for GrantReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match &self.source {
            Source::Bytes(bytes) => {
                let start =
                    usize::try_from(self.offset).map_err(|_| io::Error::other("file offset overflow"))?;
                let available =
                    bytes.get(start..).ok_or_else(|| io::Error::other("file offset beyond grant"))?;
                let count = buffer.len().min(available.len());
                buffer[..count].copy_from_slice(&available[..count]);
                self.offset += count as u64;
                Ok(count)
            }
            Source::Disk(disk) => {
                if !same_file(&disk.file, disk.size, disk.modified)? {
                    return Err(io::Error::other("the granted file changed"));
                }
                let count = usize::try_from(disk.size.saturating_sub(self.offset).min(buffer.len() as u64))
                    .map_err(|_| io::Error::other("file read length overflow"))?;
                if count == 0 {
                    return Ok(0);
                }
                #[cfg(unix)]
                let read =
                    std::os::unix::fs::FileExt::read_at(&*disk.file, &mut buffer[..count], self.offset)?;
                #[cfg(windows)]
                let read =
                    std::os::windows::fs::FileExt::seek_read(&*disk.file, &mut buffer[..count], self.offset)?;
                #[cfg(not(any(unix, windows)))]
                let read = return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "positioned file reads are unavailable",
                ));
                if read == 0 {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the granted file ended early"));
                }
                self.offset += read as u64;
                Ok(read)
            }
            Source::Unavailable => Err(io::Error::new(io::ErrorKind::NotFound, "file source unavailable")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::tests::TempDir;

    #[test]
    fn a_file_crosses_with_a_reference_and_its_bytes() {
        let temp = TempDir::new("files");
        let path = temp.0.join("notes.txt");
        fs::write(&path, b"hello").unwrap();
        let mut files = Files::new();
        let file = files.record(&path, Some("text/plain".into())).unwrap();
        assert_eq!(
            (file.reference, file.name.as_str(), file.mime_type.as_str(), file.size),
            (1, "notes.txt", "text/plain", 5)
        );
        assert_eq!(file.bytes.as_deref(), Some(&b"hello"[..]));
        assert_eq!(files.path(1), Some(path.as_path()));
        // Each giving is a new reference; an unknown type is octet-stream.
        let again = files.record(&path, None).unwrap();
        assert_eq!((again.reference, again.mime_type.as_str()), (2, UNKNOWN_TYPE));
        assert_eq!(files.record(&path, Some(String::new())).unwrap().mime_type, UNKNOWN_TYPE);
        assert_eq!(files.path(9), None);
    }

    #[test]
    fn a_large_file_crosses_without_its_bytes() {
        let temp = TempDir::new("files-large");
        let path = temp.0.join("large.bin");
        let file = fs::File::create(&path).unwrap();
        file.set_len(RESPONSE_SIZE + 1).unwrap();
        let record = Files::new().record(&path, None).unwrap();
        assert_eq!((record.size, record.bytes), (RESPONSE_SIZE + 1, None));
        let exact = temp.0.join("exact.bin");
        fs::File::create(&exact).unwrap().set_len(RESPONSE_SIZE).unwrap();
        assert!(Files::new().record(&exact, None).unwrap().bytes.is_some(), "the limit itself has bytes");
    }

    #[test]
    fn only_readable_files_cross() {
        let temp = TempDir::new("files-missing");
        let mut files = Files::new();
        assert!(files.record(&temp.0.join("missing"), None).is_err());
        assert!(files.record(&temp.0, None).is_err(), "a folder is no file");
        let path = temp.0.join("a");
        fs::write(&path, b"a").unwrap();
        assert_eq!(files.record(&path, None).unwrap().reference, 1, "failures take no reference");
    }

    #[cfg(target_vendor = "apple")]
    #[test]
    fn a_directory_keeps_relative_paths_and_all_file_bytes() {
        let temp = TempDir::new("directory-files");
        fs::create_dir_all(temp.0.join("pages/nested/empty")).unwrap();
        fs::write(temp.0.join("package.dsn"), b"manifest").unwrap();
        fs::write(temp.0.join("pages/nested/home.dsn"), b"page").unwrap();
        let directory = Directory::open(&temp.0).unwrap();
        let paths = directory.paths().unwrap();
        assert_eq!(
            paths.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
            ["package.dsn", "pages/nested/home.dsn"]
        );
        let typed = paths.into_iter().map(|(name, path)| (name, path, None)).collect::<Vec<_>>();
        let records = Files::new().directory_records(&directory, &typed).unwrap();
        assert_eq!(records[1].1.name, "home.dsn");
        assert_eq!(records[1].1.bytes.as_deref(), Some(b"page".as_slice()));
        let empty = TempDir::new("directory-empty");
        assert!(Directory::open(&empty.0).unwrap().paths().unwrap().is_empty());
        fs::write(empty.0.join("cafe\u{301}.dsn"), b"nfc").unwrap();
        assert_eq!(Directory::open(&empty.0).unwrap().paths().unwrap()[0].0, "caf\u{e9}.dsn");
    }

    #[cfg(target_vendor = "apple")]
    #[test]
    fn a_directory_does_not_drop_oversize_file_bytes() {
        let temp = TempDir::new("directory-large");
        let path = temp.0.join("large.dsn");
        fs::File::create(&path).unwrap().set_len(RESPONSE_SIZE + 1).unwrap();
        let directory = Directory::open(&temp.0).unwrap();
        assert!(directory.paths().unwrap_err().0.contains("larger"));
        assert!(
            Files::new()
                .directory_records(&directory, &[("large.dsn".into(), PathBuf::from("large.dsn"), None)])
                .is_err()
        );
        fs::File::create(temp.0.join("exact.dsn")).unwrap().set_len(RESPONSE_SIZE).unwrap();
        fs::remove_file(temp.0.join("large.dsn")).unwrap();
        assert!(directory.paths().unwrap_err().0.contains("larger"), "path bytes also count");
    }

    #[cfg(target_vendor = "apple")]
    #[test]
    fn a_directory_does_not_follow_symbolic_links() {
        let temp = TempDir::new("directory-link");
        let outside = TempDir::new("directory-outside");
        fs::write(outside.0.join("secret"), b"private").unwrap();
        std::os::unix::fs::symlink(&outside.0, temp.0.join("linked")).unwrap();
        assert!(Directory::open(&temp.0).unwrap().paths().is_err());
        assert!(Directory::open(&temp.0.join("linked")).is_err());
    }

    #[cfg(target_vendor = "apple")]
    #[test]
    fn a_listed_file_replaced_by_a_link_cannot_escape_the_directory() {
        let temp = TempDir::new("directory-file-race");
        let outside = TempDir::new("directory-file-outside");
        let path = temp.0.join("selected.dsn");
        let external = outside.0.join("selected.dsn");
        fs::write(&path, b"selected").unwrap();
        fs::write(&external, b"private").unwrap();
        let directory = Directory::open(&temp.0).unwrap();
        let paths =
            directory.paths().unwrap().into_iter().map(|(name, path)| (name, path, None)).collect::<Vec<_>>();
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&external, &path).unwrap();
        let mut files = Files::new();
        assert!(files.directory_records(&directory, &paths).is_err());
        assert!(files.path(1).is_none(), "no outside file was given a reference");
    }

    #[cfg(target_vendor = "apple")]
    #[test]
    fn a_listed_ancestor_replaced_by_a_link_cannot_escape_the_directory() {
        let temp = TempDir::new("directory-parent-race");
        let outside = TempDir::new("directory-parent-outside");
        fs::create_dir(temp.0.join("nested")).unwrap();
        fs::write(temp.0.join("nested/selected.dsn"), b"selected").unwrap();
        fs::write(outside.0.join("selected.dsn"), b"private").unwrap();
        let directory = Directory::open(&temp.0).unwrap();
        let paths =
            directory.paths().unwrap().into_iter().map(|(name, path)| (name, path, None)).collect::<Vec<_>>();
        fs::rename(temp.0.join("nested"), temp.0.join("moved")).unwrap();
        std::os::unix::fs::symlink(&outside.0, temp.0.join("nested")).unwrap();
        let mut files = Files::new();
        assert!(files.directory_records(&directory, &paths).is_err());
        assert!(files.path(1).is_none(), "no outside file was given a reference");
    }
    #[test]
    fn in_memory_file_content_never_grants_a_filesystem_path() {
        let mut files = Files::new();
        let source = File {
            reference: 99,
            name: "../not-a-file-grant".into(),
            mime_type: "application/octet-stream".into(),
            size: 3,
            bytes: Some(vec![0, 255, 7]),
        };
        let given = files.content(&source);
        assert_eq!(given.bytes, source.bytes);
        assert_eq!(given.size, 3);
        assert!(
            files.path(given.reference).is_none(),
            "content bytes must not fabricate a filesystem grant from their display name"
        );
    }
}
