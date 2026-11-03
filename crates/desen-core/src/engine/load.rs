//! Loading a package archive (spec 09 §7.1–§7.3) up to its document.
//!
//! The steps run in the spec's order and stop at the first failure: hash,
//! archive, header, engine requirement, parse. Checking and compiling the
//! document come after this module.

use desen_frame::{Load, LoadFailure};

use crate::base::archive::Archive;
use crate::base::sha256::{Digest, sha256};
use crate::diag::{Diagnostic, Location};
use crate::syntax::document::{Content, Package};
use crate::syntax::folder::Folder;
use crate::syntax::read_folder;
use crate::value::Value;

/// Language/runtime compatibility (09 §8.3), independent of the product release.
pub const ENGINE_VERSION: (u32, u32, u32) = (1, 0, 0);

/// The language majors this engine runs.
pub const LANGUAGE_MAJOR: u32 = 1;

/// A package that passed the load steps before checking.
#[derive(Debug)]
pub struct LoadedDocument {
    pub hash: Digest,
    pub package: Package,
    pub images: crate::runtime::images::Catalog,
    pub(crate) fonts: crate::text::package::PackageFonts,
    /// Parse warnings, if any; a parse error fails the load instead.
    pub diagnostics: Vec<Diagnostic>,
    /// The archive's entries by path (09 §7.1), which the running package
    /// reads as `data.package.files`. The engine moves them into it.
    pub files: Vec<(String, Vec<u8>)>,
    /// The native reader retains vendor boundaries for compilation.
    pub(crate) folder: Option<Folder>,
}

/// Why a load failed (09 §7.3): the reason and the diagnostics that
/// explain it. The first diagnostic is the R7401 that every failed load
/// reports, with no file or place (10 §2.2); the diagnostics of the step
/// that failed follow it, located where they have a place.
#[derive(Debug)]
pub struct LoadError {
    pub hash: Digest,
    pub reason: LoadFailure,
    pub diagnostics: Vec<Diagnostic>,
}

impl LoadError {
    /// A failed load: R7401 saying `what` failed, then `causes`.
    pub fn new(hash: Digest, reason: LoadFailure, what: &str, causes: Vec<Diagnostic>) -> LoadError {
        let mut diagnostics = Vec::with_capacity(causes.len() + 1);
        diagnostics.push(Diagnostic::new("R7401", format!("The package failed to load: {what}.")));
        diagnostics.extend(causes);
        LoadError { hash, reason, diagnostics }
    }
}

/// Runs the load steps of 09 §7.3 items 1–5 (parse) on a `load` message.
///
/// A loaded package is never compiled error-tolerantly (09 §1.1 item 3):
/// when parsing reports any error diagnostic, the load fails with
/// `LoadFailure::Check`, R7401 and the parse diagnostics.
pub fn load_document(load: &Load) -> Result<LoadedDocument, LoadError> {
    let hash = sha256(&load.archive);
    let fail = |reason, what: &str, causes| Err(LoadError::new(hash, reason, what, causes));
    if let Some(expected) = load.hash
        && expected != hash
    {
        return fail(LoadFailure::Hash, "the archive does not match its hash", Vec::new());
    }
    let archive = match Archive::read(&load.archive) {
        Ok(archive) => archive,
        Err(error) => {
            return fail(LoadFailure::Archive, &format!("its archive is malformed ({error})"), Vec::new());
        }
    };
    let Some(manifest_bytes) = archive.get("package.dsn") else {
        return fail(
            LoadFailure::Archive,
            "its archive has no `package.dsn`",
            vec![Diagnostic::new("D6007", "The package has no `package.dsn`.").in_file("package.dsn")],
        );
    };
    match read_header(manifest_bytes) {
        Some(LANGUAGE_MAJOR) => {}
        Some(major) => {
            return fail(
                LoadFailure::Engine,
                &format!("this engine does not run language {major}"),
                vec![
                    Diagnostic::new("D6009", format!("This engine runs language 1, not language {major}."))
                        .in_file("package.dsn")
                        .at(Location { line: 1, column: 1, end_line: 1, end_column: 1 }),
                ],
            );
        }
        None => {
            return fail(
                LoadFailure::Header,
                "`package.dsn` does not start with its `desen 1` header",
                vec![
                    Diagnostic::new("D0114", "The first line of `package.dsn` must be `desen 1`.")
                        .in_file("package.dsn")
                        .at(Location::point(1, 1)),
                ],
            );
        }
    }
    let files: Vec<(String, Vec<u8>)> =
        archive.entries().iter().map(|entry| (entry.path.clone(), entry.bytes.clone())).collect();
    let nesting = super::package::vendor_depth_diagnostics(&files);
    if !nesting.is_empty() {
        return fail(LoadFailure::Check, "its vendored sources exceed the nesting limit", nesting);
    }
    let contents =
        files.iter().map(|(path, bytes)| (path.clone(), Content::from_bytes(path, bytes.clone()))).collect();
    let folder = read_folder(contents, &[]);
    let mut diagnostics = folder.diagnostics.clone();
    if !folder.has_manifest {
        return fail(LoadFailure::Check, DOES_NOT_PARSE, diagnostics);
    }
    let package = folder.package.clone();
    if let Some(required) = required_engine(&package)
        && !satisfies(ENGINE_VERSION, required)
    {
        let (major, minor) = required;
        return fail(
            LoadFailure::Engine,
            &format!(
                "it needs engine {major}.{minor}, and this engine is {}.{}",
                ENGINE_VERSION.0, ENGINE_VERSION.1
            ),
            Vec::new(),
        );
    }
    let mut images = crate::runtime::images::Catalog::from_folder(&folder);
    if !diagnostics.iter().any(Diagnostic::is_error) {
        diagnostics.extend(images.validate(&folder));
    }
    if diagnostics.iter().any(Diagnostic::is_error) {
        return fail(LoadFailure::Check, DOES_NOT_PARSE, diagnostics);
    }
    Ok(LoadedDocument {
        hash,
        package,
        images,
        fonts: Default::default(),
        diagnostics,
        files,
        folder: Some(folder),
    })
}

const DOES_NOT_PARSE: &str = "some of its files do not parse";

/// The mini-reader of 01 §7.14: `desen`, one space, a major without leading
/// zeros and a line feed, as the file's first bytes.
pub fn read_header(bytes: &[u8]) -> Option<u32> {
    let rest = bytes.strip_prefix(b"desen ")?;
    let end = rest.iter().position(|b| *b == b'\n')?;
    let digits = rest.get(..end)?;
    if digits.is_empty() || digits.first() == Some(&b'0') || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// The manifest's `engine` requirement as (major, minor).
fn required_engine(package: &Package) -> Option<(u32, u32)> {
    let member =
        package.manifest.options.iter().find(|(name, _)| name == "engine").map(|(_, member)| member)?;
    let Value::Text(text) = &member.value else { return None };
    let (major, minor) = text.split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// Whether engine `version` satisfies a `"MAJOR.MINOR"` requirement
/// (09 §8.3 item 3).
pub fn satisfies(version: (u32, u32, u32), (major, minor): (u32, u32)) -> bool {
    (version.0 == major && version.1 >= minor) || version.0 == major.saturating_add(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::archive::Entry;

    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let entries = files
            .iter()
            .map(|(path, text)| Entry { path: path.to_string(), bytes: text.as_bytes().to_vec() })
            .collect();
        Archive::from_entries(entries).unwrap().to_bytes()
    }

    fn load(bytes: Vec<u8>) -> Load {
        Load { archive: bytes, hash: None, bindings: None }
    }

    const MANIFEST: &str =
        "desen 1\n\npackage acme/app\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

    #[test]
    fn loads_a_small_package() {
        let bytes = archive(&[("package.dsn", MANIFEST), ("screens/home.dsn", "thing home\n")]);
        let loaded = load_document(&load(bytes.clone())).unwrap();
        assert_eq!(loaded.hash, sha256(&bytes));
        assert!(loaded.package.screen("home").is_some());
    }

    #[test]
    fn checks_the_hash_first() {
        let bytes = archive(&[("package.dsn", MANIFEST)]);
        let mut message = load(bytes);
        message.hash = Some([0; 32]);
        assert_eq!(load_document(&message).unwrap_err().reason, LoadFailure::Hash);
    }

    #[test]
    fn rejects_bad_archives_headers_and_engines() {
        assert_eq!(
            load_document(&load(b"not an archive".to_vec())).unwrap_err().reason,
            LoadFailure::Archive
        );
        let no_header = archive(&[("package.dsn", "package acme/app\n")]);
        assert_eq!(load_document(&load(no_header)).unwrap_err().reason, LoadFailure::Header);
        let major_two = archive(&[("package.dsn", "desen 2\n\npackage acme/app\n")]);
        assert_eq!(load_document(&load(major_two)).unwrap_err().reason, LoadFailure::Engine);
        let newer = MANIFEST.replace("\"1.0\"", "\"1.4\"");
        let newer = archive(&[("package.dsn", &newer), ("screens/home.dsn", "thing home\n")]);
        assert_eq!(load_document(&load(newer)).unwrap_err().reason, LoadFailure::Engine);
    }

    #[test]
    fn rejects_a_package_with_a_file_that_does_not_parse() {
        let bytes = archive(&[
            ("package.dsn", MANIFEST),
            ("screens/home.dsn", "thing home\n"),
            ("templates/broken.dsn", "thing broken\n  geometry.size: (((\n"),
        ]);
        let error = load_document(&load(bytes)).unwrap_err();
        assert_eq!(error.reason, LoadFailure::Check);
        assert!(causes(&error).contains(&("D0007", "templates/broken.dsn", true)), "{:?}", error.diagnostics);
    }

    #[test]
    fn rejects_a_manifest_that_does_not_parse() {
        let bytes = archive(&[("package.dsn", "desen 1\n\npackage acme/app\n  version: (((\n")]);
        let error = load_document(&load(bytes)).unwrap_err();
        assert_eq!(error.reason, LoadFailure::Check);
        assert!(causes(&error).iter().any(|(_, file, located)| *file == "package.dsn" && *located));
    }

    /// The step's own diagnostics of a failed load as (code, file, located),
    /// after checking that R7401 comes first, once, with no file or place.
    fn causes(error: &LoadError) -> Vec<(&str, &str, bool)> {
        let all = &error.diagnostics;
        let first = all.first().map(|d| (d.code, d.file.as_str(), d.location));
        assert_eq!(first, Some(("R7401", "", None)), "{all:?}");
        assert_eq!(all.iter().filter(|d| d.code == "R7401").count(), 1, "{all:?}");
        all.iter().skip(1).map(|d| (d.code, d.file.as_str(), d.location.is_some())).collect()
    }

    #[test]
    fn every_failed_load_reports_r7401_with_its_causes() {
        let mut hashed = load(archive(&[("package.dsn", MANIFEST)]));
        hashed.hash = Some([0; 32]);
        assert!(causes(&load_document(&hashed).unwrap_err()).is_empty());
        assert!(causes(&load_document(&load(b"not an archive".to_vec())).unwrap_err()).is_empty());
        let no_manifest = archive(&[("screens/home.dsn", "thing home\n")]);
        let error = load_document(&load(no_manifest)).unwrap_err();
        assert_eq!(causes(&error), [("D6007", "package.dsn", false)]);
        let no_header = archive(&[("package.dsn", "package acme/app\n")]);
        let error = load_document(&load(no_header)).unwrap_err();
        assert_eq!(causes(&error), [("D0114", "package.dsn", true)]);
        let major_two = archive(&[("package.dsn", "desen 2\n\npackage acme/app\n")]);
        let error = load_document(&load(major_two)).unwrap_err();
        assert_eq!(causes(&error), [("D6009", "package.dsn", true)]);
        let newer = MANIFEST.replace("\"1.0\"", "\"1.4\"");
        let newer = archive(&[("package.dsn", &newer), ("screens/home.dsn", "thing home\n")]);
        let error = load_document(&load(newer)).unwrap_err();
        assert!(causes(&error).is_empty());
        assert!(error.diagnostics.iter().any(|d| d.message.contains("engine 1.4")));
    }

    #[test]
    fn the_engine_requirement_comes_before_parse_errors() {
        let newer = MANIFEST.replace("\"1.0\"", "\"1.4\"");
        let bytes = archive(&[("package.dsn", &newer), ("screens/home.dsn", "thing home\n  a: (((\n")]);
        assert_eq!(load_document(&load(bytes)).unwrap_err().reason, LoadFailure::Engine);
    }

    #[test]
    fn header_reader_is_exact() {
        assert_eq!(read_header(b"desen 1\n"), Some(1));
        assert_eq!(read_header(b"desen 12\npackage"), Some(12));
        assert_eq!(read_header(b"desen 01\n"), None);
        assert_eq!(read_header(b"desen  1\n"), None);
        assert_eq!(read_header(b"// c\ndesen 1\n"), None);
        assert_eq!(read_header(b"desen 1"), None);
    }

    #[test]
    fn engine_requirement_rules() {
        assert!(satisfies((1, 0, 0), (1, 0)));
        assert!(!satisfies((1, 0, 0), (1, 1)));
        assert!(satisfies((2, 0, 0), (1, 9)));
        assert!(!satisfies((3, 0, 0), (1, 0)));
    }
}
