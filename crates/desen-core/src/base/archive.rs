//! The package archive `DSNPKG1` (spec 09 §7.1) and the package hash
//! (§7.2).
//!
//! Layout: the bytes `DSNPKG1` and a LF, then one entry per file in code
//! point order of its path. An entry is the path's UTF-8 bytes, a 0x00 byte,
//! the 8-byte big-endian length and the file's bytes.

use std::fmt;
use std::path::{Path, PathBuf};

use super::sha256::{Digest, Sha256};

pub const MAGIC: &[u8; 8] = b"DSNPKG1\n";

/// One file of a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Relative to the package folder, `/`-separated.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// Why bytes or entries do not form a valid archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    /// The input does not start with `DSNPKG1` and a LF.
    BadMagic,
    /// An entry ends before its path terminator, length or content.
    Truncated { offset: usize },
    /// A path is not UTF-8.
    PathNotUtf8 { offset: usize },
    /// A path is empty, has an empty, hidden or NUL-containing component,
    /// or starts with `/`.
    InvalidPath { path: String },
    /// A path repeats or does not follow the previous one in code point
    /// order.
    OutOfOrder { path: String },
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArchiveError::BadMagic => write!(f, "not a package archive"),
            ArchiveError::Truncated { offset } => write!(f, "archive truncated at byte {offset}"),
            ArchiveError::PathNotUtf8 { offset } => write!(f, "archive path at byte {offset} is not UTF-8"),
            ArchiveError::InvalidPath { path } => write!(f, "invalid archive path `{path}`"),
            ArchiveError::OutOfOrder { path } => {
                write!(f, "archive path `{path}` is repeated or out of order")
            }
        }
    }
}

/// A package's files, sorted by path in code point order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Archive {
    entries: Vec<Entry>,
}

impl Archive {
    /// Sorts `entries` and checks their paths. A path given twice is
    /// `OutOfOrder`.
    pub fn from_entries(mut entries: Vec<Entry>) -> Result<Archive, ArchiveError> {
        // UTF-8 byte order is code point order.
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        check_paths(&entries)?;
        Ok(Archive { entries })
    }

    /// Reads archive bytes. Every malformed input is an error; nothing is
    /// assumed about the input.
    pub fn read(bytes: &[u8]) -> Result<Archive, ArchiveError> {
        let mut rest = bytes.strip_prefix(MAGIC.as_slice()).ok_or(ArchiveError::BadMagic)?;
        let mut offset = MAGIC.len();
        let mut entries = Vec::new();
        while !rest.is_empty() {
            let nul = rest.iter().position(|&b| b == 0).ok_or(ArchiveError::Truncated { offset })?;
            let (path_bytes, after_path) = rest.split_at(nul);
            let path = std::str::from_utf8(path_bytes)
                .map_err(|_| ArchiveError::PathNotUtf8 { offset })?
                .to_string();
            let after_nul = after_path.get(1..).unwrap_or(&[]);
            let length_offset = offset.saturating_add(nul).saturating_add(1);
            let (length_bytes, content) = after_nul
                .split_first_chunk::<8>()
                .ok_or(ArchiveError::Truncated { offset: length_offset })?;
            let content_offset = length_offset.saturating_add(8);
            let length = usize::try_from(u64::from_be_bytes(*length_bytes))
                .ok()
                .filter(|&length| length <= content.len())
                .ok_or(ArchiveError::Truncated { offset: content_offset })?;
            let (file, next) = content.split_at(length);
            entries.push(Entry { path, bytes: file.to_vec() });
            rest = next;
            offset = content_offset.saturating_add(length);
        }
        check_paths(&entries)?;
        Ok(Archive { entries })
    }

    /// The archive bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let size = self.entries.iter().fold(MAGIC.len(), |sum, entry| {
            sum.saturating_add(entry.path.len()).saturating_add(9).saturating_add(entry.bytes.len())
        });
        let mut out = Vec::with_capacity(size);
        self.write_pieces(|piece| out.extend_from_slice(piece));
        out
    }

    /// The package hash: the SHA-256 of the archive bytes (spec 09 §7.2).
    pub fn hash(&self) -> Digest {
        let mut hasher = Sha256::new();
        self.write_pieces(|piece| hasher.update(piece));
        hasher.finish()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn into_entries(self) -> Vec<Entry> {
        self.entries
    }

    /// The bytes of the file at `path`.
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.entries
            .binary_search_by(|entry| entry.path.as_str().cmp(path))
            .ok()
            .and_then(|index| self.entries.get(index))
            .map(|entry| entry.bytes.as_slice())
    }

    fn write_pieces(&self, mut sink: impl FnMut(&[u8])) {
        sink(MAGIC);
        for entry in &self.entries {
            sink(entry.path.as_bytes());
            sink(&[0]);
            sink(&(entry.bytes.len() as u64).to_be_bytes());
            sink(&entry.bytes);
        }
    }
}

fn check_paths(entries: &[Entry]) -> Result<(), ArchiveError> {
    let mut previous: Option<&str> = None;
    for entry in entries {
        let path = entry.path.as_str();
        if !is_valid_path(path) {
            return Err(ArchiveError::InvalidPath { path: path.to_string() });
        }
        if previous.is_some_and(|previous| previous >= path) {
            return Err(ArchiveError::OutOfOrder { path: path.to_string() });
        }
        previous = Some(path);
    }
    Ok(())
}

/// A relative `/`-separated path whose every component is non-empty, not
/// hidden (spec 02 §2.1) and free of NUL, the entry terminator.
pub fn is_valid_path(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|component| {
            !component.is_empty() && !component.starts_with('.') && !component.contains('\0')
        })
}

/// Why a package folder could not be archived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderError {
    /// The file system refused an operation on `path`.
    Io { path: PathBuf, message: String },
    /// An entry that is neither a regular file nor a folder, such as a
    /// symbolic link or a device (D6001, spec 02 §2.2).
    NotRegular { path: String },
    /// A file or folder name that is not UTF-8.
    NameNotUtf8 { path: PathBuf },
    /// The collected paths do not form an archive. File system names are
    /// non-empty, unique and free of `/` and NUL, so this is not expected.
    Archive(ArchiveError),
}

impl FolderError {
    /// The registry code a checker reports for this error, if any.
    pub fn code(&self) -> Option<&'static str> {
        match self {
            FolderError::NotRegular { .. } => Some("D6001"),
            FolderError::Io { .. } | FolderError::NameNotUtf8 { .. } | FolderError::Archive(_) => None,
        }
    }
}

impl fmt::Display for FolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FolderError::Io { path, message } => write!(f, "{}: {message}", path.display()),
            FolderError::NotRegular { path } => write!(f, "{path}: not a regular file"),
            FolderError::NameNotUtf8 { path } => write!(f, "{}: name is not UTF-8", path.display()),
            FolderError::Archive(error) => write!(f, "{error}"),
        }
    }
}

/// A package folder as its readers see it (spec 02 §2.1, §2.2).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Folder {
    /// Every regular file whose path has no hidden component, sorted by
    /// path.
    pub files: Vec<Entry>,
    /// Every entry that is neither a regular file nor a folder, such as a
    /// symbolic link or a device (D6001), sorted. It is never followed or
    /// read.
    pub not_regular: Vec<String>,
}

/// Reads a package folder. Hidden entries are skipped without being
/// inspected (spec 02 §2.1); folders only contribute their entries.
/// Symbolic links are never followed.
pub fn read_folder(root: &Path) -> Result<Folder, FolderError> {
    let io_error = |path: &Path, error: std::io::Error| FolderError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    };
    let mut folder = Folder::default();
    // An explicit stack keeps deep trees from exhausting the call stack.
    let mut pending: Vec<(PathBuf, String)> = vec![(root.to_path_buf(), String::new())];
    while let Some((path, prefix)) = pending.pop() {
        let listing = std::fs::read_dir(&path).map_err(|error| io_error(&path, error))?;
        for item in listing {
            let item = item.map_err(|error| io_error(&path, error))?;
            let name = item.file_name();
            if name.as_encoded_bytes().first() == Some(&b'.') {
                continue;
            }
            let full = item.path();
            let name = name.to_str().ok_or_else(|| FolderError::NameNotUtf8 { path: full.clone() })?;
            let relative = if prefix.is_empty() { name.to_string() } else { format!("{prefix}/{name}") };
            let kind = item.file_type().map_err(|error| io_error(&full, error))?;
            if kind.is_dir() {
                pending.push((full, relative));
            } else if kind.is_file() {
                let bytes = std::fs::read(&full).map_err(|error| io_error(&full, error))?;
                folder.files.push(Entry { path: relative, bytes });
            } else {
                folder.not_regular.push(relative);
            }
        }
    }
    // UTF-8 byte order is code point order.
    folder.files.sort_by(|a, b| a.path.cmp(&b.path));
    folder.not_regular.sort();
    Ok(folder)
}

/// Archives a package folder: every regular file whose path has no hidden
/// component, `packages/` and `embedded/` included (spec 09 §7.1). An entry
/// that is not a regular file fails the archive (the first in path order).
pub fn archive_folder(root: &Path) -> Result<Archive, FolderError> {
    let folder = read_folder(root)?;
    if let Some(path) = folder.not_regular.into_iter().next() {
        return Err(FolderError::NotRegular { path });
    }
    Archive::from_entries(folder.files).map_err(FolderError::Archive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::sha256::to_hex;

    fn entry(path: &str, bytes: &[u8]) -> Entry {
        Entry { path: path.to_string(), bytes: bytes.to_vec() }
    }

    #[test]
    fn writes_the_documented_layout() {
        let archive =
            Archive::from_entries(vec![entry("screens/home.dsn", b"hi"), entry("package.dsn", b"desen 1\n")])
                .unwrap();
        let mut expected = b"DSNPKG1\n".to_vec();
        expected.extend_from_slice(b"package.dsn\0");
        expected.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 8]);
        expected.extend_from_slice(b"desen 1\n");
        expected.extend_from_slice(b"screens/home.dsn\0");
        expected.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 2]);
        expected.extend_from_slice(b"hi");
        assert_eq!(archive.to_bytes(), expected);
        assert_eq!(archive.hash(), crate::base::sha256::sha256(&expected));
        assert_eq!(Archive::read(&expected).unwrap(), archive);
        assert_eq!(archive.get("package.dsn"), Some(b"desen 1\n".as_slice()));
        assert_eq!(archive.get("missing.dsn"), None);
    }

    #[test]
    fn empty_archive_is_just_the_magic() {
        let archive = Archive::from_entries(Vec::new()).unwrap();
        assert_eq!(archive.to_bytes(), MAGIC.to_vec());
        assert_eq!(to_hex(&archive.hash()), to_hex(&crate::base::sha256::sha256(b"DSNPKG1\n")));
        assert!(Archive::read(MAGIC).unwrap().entries().is_empty());
    }

    #[test]
    fn sorts_by_code_point() {
        // 'Z' (U+005A) < 'a' (U+0061) < 'é' (U+00E9) < '中' (U+4E2D) < '😀' (U+1F600).
        let archive = Archive::from_entries(vec![
            entry("😀", b""),
            entry("中", b""),
            entry("é", b""),
            entry("a", b""),
            entry("Z", b""),
            entry("a/b", b""),
        ])
        .unwrap();
        let paths: Vec<&str> = archive.entries().iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["Z", "a", "a/b", "é", "中", "😀"]);
    }

    #[test]
    fn rejects_bad_entries() {
        for bad in ["", "/a", "a/", "a//b", ".hidden", "a/.git/x", "a/./b", "a/../b", "a\0b"] {
            assert_eq!(
                Archive::from_entries(vec![entry(bad, b"")]),
                Err(ArchiveError::InvalidPath { path: bad.to_string() }),
                "{bad:?}"
            );
        }
        assert_eq!(
            Archive::from_entries(vec![entry("a", b"1"), entry("a", b"2")]),
            Err(ArchiveError::OutOfOrder { path: "a".to_string() })
        );
    }

    #[test]
    fn rejects_malformed_bytes() {
        let good =
            Archive::from_entries(vec![entry("a.dsn", b"abc"), entry("b.dsn", b"")]).unwrap().to_bytes();
        assert_eq!(Archive::read(b""), Err(ArchiveError::BadMagic));
        assert_eq!(Archive::read(b"DSNPKG2\n"), Err(ArchiveError::BadMagic));
        assert_eq!(Archive::read(b"DSNPKG1"), Err(ArchiveError::BadMagic));
        // Every proper prefix after the magic is truncated, except the one
        // that ends right after the first entry.
        let first_end = MAGIC.len() + "a.dsn".len() + 1 + 8 + 3;
        assert_eq!(Archive::read(&good[..first_end]).unwrap().entries().len(), 1);
        for cut in (MAGIC.len() + 1..good.len()).filter(|&cut| cut != first_end) {
            assert!(
                matches!(Archive::read(&good[..cut]), Err(ArchiveError::Truncated { .. })),
                "cut at {cut}"
            );
        }
        let mut huge = b"DSNPKG1\na\0".to_vec();
        huge.extend_from_slice(&u64::MAX.to_be_bytes());
        assert!(matches!(Archive::read(&huge), Err(ArchiveError::Truncated { .. })));
        let mut not_utf8 = b"DSNPKG1\n\xff\0".to_vec();
        not_utf8.extend_from_slice(&[0; 8]);
        assert_eq!(Archive::read(&not_utf8), Err(ArchiveError::PathNotUtf8 { offset: 8 }));
        let mut unsorted = b"DSNPKG1\nb\0".to_vec();
        unsorted.extend_from_slice(&[0; 8]);
        unsorted.extend_from_slice(b"a\0");
        unsorted.extend_from_slice(&[0; 8]);
        assert_eq!(Archive::read(&unsorted), Err(ArchiveError::OutOfOrder { path: "a".to_string() }));
        let mut hidden = b"DSNPKG1\n.DS_Store\0".to_vec();
        hidden.extend_from_slice(&[0; 8]);
        assert!(matches!(Archive::read(&hidden), Err(ArchiveError::InvalidPath { .. })));
    }

    #[test]
    fn arbitrary_bytes_never_panic() {
        let good =
            Archive::from_entries(vec![entry("a.dsn", b"abc"), entry("b/c.dsn", b"xyz")]).unwrap().to_bytes();
        let mut rng = crate::base::rng::SplitMix64::new(7);
        for _ in 0..5000 {
            let mut bytes = good.clone();
            let flips = 1 + (rng.next_u64() % 4) as usize;
            for _ in 0..flips {
                let index = (rng.next_u64() % bytes.len() as u64) as usize;
                bytes[index] = rng.next_u64() as u8;
            }
            let _ = Archive::read(&bytes);
        }
    }

    struct TempFolder(PathBuf);

    impl TempFolder {
        fn new(name: &str) -> TempFolder {
            let path = std::env::temp_dir().join(format!("desen-archive-test-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            TempFolder(path)
        }

        fn write(&self, relative: &str, bytes: &[u8]) {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn archives_a_folder() {
        let folder = TempFolder::new("folder");
        folder.write("package.dsn", b"desen 1\n");
        folder.write("screens/home.dsn", b"screen home\n");
        folder.write("packages/ui/package.dsn", b"desen 1\n");
        folder.write("embedded/acme/chat@1.0.0/package.dsn", b"desen 1\n");
        folder.write(".DS_Store", b"junk");
        folder.write("screens/.hidden.dsn", b"junk");
        folder.write(".git/HEAD", b"junk");
        std::fs::create_dir_all(folder.0.join("assets/empty")).unwrap();
        let archive = archive_folder(&folder.0).unwrap();
        let paths: Vec<&str> = archive.entries().iter().map(|e| e.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "embedded/acme/chat@1.0.0/package.dsn",
                "package.dsn",
                "packages/ui/package.dsn",
                "screens/home.dsn"
            ]
        );
        assert_eq!(archive.get("screens/home.dsn"), Some(b"screen home\n".as_slice()));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symbolic_links() {
        let folder = TempFolder::new("symlink");
        folder.write("package.dsn", b"desen 1\n");
        std::os::unix::fs::symlink(folder.0.join("package.dsn"), folder.0.join("link.dsn")).unwrap();
        let error = archive_folder(&folder.0).unwrap_err();
        assert_eq!(error, FolderError::NotRegular { path: "link.dsn".to_string() });
        assert_eq!(error.code(), Some("D6001"));
        // A hidden symbolic link is skipped like any hidden entry.
        std::fs::remove_file(folder.0.join("link.dsn")).unwrap();
        std::os::unix::fs::symlink(folder.0.join("package.dsn"), folder.0.join(".link")).unwrap();
        assert_eq!(archive_folder(&folder.0).unwrap().entries().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn reads_every_entry_that_is_not_a_regular_file() {
        let folder = TempFolder::new("not-regular");
        folder.write("package.dsn", b"desen 1\n");
        folder.write("outside/home.dsn", b"thing home\n");
        std::fs::create_dir_all(folder.0.join("screens")).unwrap();
        std::os::unix::fs::symlink(folder.0.join("outside/home.dsn"), folder.0.join("screens/home.dsn"))
            .unwrap();
        std::os::unix::fs::symlink(folder.0.join("outside"), folder.0.join("templates")).unwrap();
        std::os::unix::fs::symlink("/nonexistent/desen", folder.0.join(".dangling")).unwrap();
        let read = read_folder(&folder.0).unwrap();
        let paths: Vec<&str> = read.files.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["outside/home.dsn", "package.dsn"]);
        assert_eq!(read.not_regular, ["screens/home.dsn", "templates"]);
        // The archive fails on the first of them in path order.
        assert_eq!(
            archive_folder(&folder.0).unwrap_err(),
            FolderError::NotRegular { path: "screens/home.dsn".to_string() }
        );
    }

    #[cfg(unix)]
    #[test]
    fn skips_a_hidden_name_before_reading_it_as_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let folder = TempFolder::new("hidden-bytes");
        folder.write("package.dsn", b"desen 1\n");
        let name = std::ffi::OsStr::from_bytes(b".\xff");
        // Some file systems (APFS) refuse names that are not UTF-8.
        if std::fs::write(folder.0.join(name), b"junk").is_err() {
            return;
        }
        assert_eq!(read_folder(&folder.0).unwrap().files.len(), 1);
    }

    #[test]
    fn missing_folder_is_an_io_error() {
        let path = std::env::temp_dir().join("desen-archive-test-does-not-exist");
        assert!(matches!(archive_folder(&path), Err(FolderError::Io { .. })));
    }
}
