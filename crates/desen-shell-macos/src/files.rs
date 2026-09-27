//! Files the user gives the app, pasted today (09 §5.6): each crosses the
//! boundary as a `File` whose opaque reference the shell keeps for the
//! app's run, with its bytes when it is small enough.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use desen_frame::File;

use crate::runtime::Problem;

/// RESPONSE_SIZE (07 §16): larger files cross without their bytes.
pub const RESPONSE_SIZE: u64 = 16_777_216;

/// The type of a file whose type is unknown.
pub const UNKNOWN_TYPE: &str = "application/octet-stream";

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
        let reference = self.next;
        self.next += 1;
        self.paths.insert(reference, path.to_path_buf());
        Ok(File {
            reference,
            name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            mime_type: mime.filter(|m| !m.is_empty()).unwrap_or_else(|| UNKNOWN_TYPE.into()),
            size: bytes.as_ref().map_or(size, |b| b.len() as u64),
            bytes,
        })
    }

    /// The file a reference stands for.
    pub fn path(&self, reference: u64) -> Option<&Path> {
        self.paths.get(&reference).map(PathBuf::as_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::storage::tests::TempDir;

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
}
