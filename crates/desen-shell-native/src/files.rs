//! Files the user gives the app, pasted today (09 §5.6): each crosses the
//! boundary as a `File` whose opaque reference the shell keeps for the
//! app's run, with its bytes when it is small enough.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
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
}

impl Default for Files {
    fn default() -> Self {
        Files::new()
    }
}

impl Files {
    pub fn new() -> Self {
        Files { next: 1, paths: BTreeMap::new() }
    }

    /// Immutable bytes from an owned file-store capability. Their new
    /// reference shares the registry with picker and clipboard files.
    pub fn content(&mut self, file: &File) -> File {
        self.insert(Path::new(&file.name), Some(file.mime_type.clone()), file.size, file.bytes.clone())
    }

    /// The `File` of the regular file at `path`, whose MIME type the
    /// platform says is `mime`; a new reference each time.
    pub fn record(&mut self, path: &Path, mime: Option<String>) -> Result<File, Problem> {
        let fail = |e: std::io::Error| Problem(format!("cannot read {}: {e}", path.display()));
        let metadata = fs::metadata(path).map_err(fail)?;
        if !metadata.is_file() {
            return Err(Problem(format!("{} is not a file", path.display())));
        }
        let size = metadata.len();
        let bytes = if size <= RESPONSE_SIZE {
            // A file that grew past the limit since it was measured keeps
            // no bytes either.
            Some(fs::read(path).map_err(fail)?).filter(|b| b.len() as u64 <= RESPONSE_SIZE)
        } else {
            None
        };
        Ok(self.insert(path, mime, bytes.as_ref().map_or(size, |b| b.len() as u64), bytes))
    }

    fn insert(&mut self, path: &Path, mime: Option<String>, size: u64, bytes: Option<Vec<u8>>) -> File {
        let reference = self.next;
        self.next += 1;
        self.paths.insert(reference, path.to_path_buf());
        File {
            reference,
            name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            mime_type: mime.filter(|m| !m.is_empty()).unwrap_or_else(|| UNKNOWN_TYPE.into()),
            size,
            bytes,
        }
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
            let file =
                self.insert(&directory.path().join(path), mime.clone(), content.len() as u64, Some(content));
            records.push((relative.clone(), file));
        }
        Ok(records)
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
}
