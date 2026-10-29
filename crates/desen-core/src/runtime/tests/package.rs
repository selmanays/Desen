//! `data.package.files` (schema/04): the running package's own files.

use super::*;
use crate::value::Record;

const MANIFEST: &str = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";

/// Canonical, so its files come back from its own document unchanged.
const APP: &str = "page app

thing app
  state.derived: { $files = self.data.package.files, $parsed = parse-package($files), $again = format-package($parsed.document).files }
  structure.screen: true

  thing child
    state.derived: { $seen = self.data.package.files }
";

/// A runtime of the package in `files` that was loaded from them: the
/// archive entries it reads are exactly `files`. Its document is that of
/// its own `.dsn` files; the vendored ones are only read.
fn launch_files(files: &[(&str, &[u8])]) -> Harness {
    let texts: Vec<(&str, &str)> = files
        .iter()
        .filter(|(path, _)| path.ends_with(".dsn") && !path.starts_with("packages/"))
        .map(|(path, bytes)| (*path, std::str::from_utf8(bytes).unwrap()))
        .collect();
    let package = package_of(&texts);
    let found = crate::check::check_package(&package);
    assert!(found.is_empty(), "the design checks without a diagnostic: {found:#?}");
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_package_files(files.iter().map(|(path, bytes)| (path.to_string(), bytes.to_vec())).collect());
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    Harness { rt, host, time: 1_000.0, launched }
}

fn record_of(value: &Value) -> &Record {
    match value {
        Value::Record(record) => record,
        other => panic!("not a map: {other:?}"),
    }
}

/// schema/04 `data.package.files`: exactly the archive's entries, `.dsn`
/// files as texts and the others as files; global, so every thing reads
/// the same value. The package parses itself without a diagnostic and its
/// files come back from its document.
#[test]
fn a_running_package_reads_its_own_files() {
    for (path, text) in [("package.dsn", MANIFEST), ("pages/app.dsn", APP)] {
        let (file, _) = crate::syntax::parse_file(path, text.as_bytes());
        assert_eq!(crate::syntax::format_file(&file.unwrap()).as_deref(), Some(text), "{path} is canonical");
    }
    let svg: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"/>";
    let mut h = launch_files(&[
        ("assets/vectors/dot.svg", svg),
        ("package.dsn", MANIFEST.as_bytes()),
        ("pages/app.dsn", APP.as_bytes()),
    ]);
    assert!(h.diagnostics().is_empty());
    let app = h.find("screens/app.dsn#app");
    let child = h.find("screens/app.dsn#app/child");
    let files = h.state(app, "files");
    let read = record_of(&files);
    let paths: Vec<&str> = read.iter().map(|(path, _)| &**path).collect();
    assert_eq!(paths, ["assets/vectors/dot.svg", "package.dsn", "pages/app.dsn"]);
    assert_eq!(read.get("package.dsn"), Some(&Value::text(MANIFEST)));
    assert_eq!(read.get("pages/app.dsn"), Some(&Value::text(APP)));
    let Some(Value::File(dot)) = read.get("assets/vectors/dot.svg") else { panic!("{files:?}") };
    assert_eq!((dot.name(), dot.mime_type(), dot.bytes()), ("dot.svg", "image/svg+xml", Some(svg)));
    let seen = h.state(child, "seen");
    assert_eq!(seen, files, "every thing reads the same files");
    let Value::File(seen_dot) = record_of(&seen).get("assets/vectors/dot.svg").unwrap() else { panic!() };
    assert!(crate::value::FileRef::ptr_eq(seen_dot, dot), "and the same file");
    let parsed = h.state(app, "parsed");
    let parsed = record_of(&parsed);
    assert_eq!(parsed.get("diagnostics"), Some(&Value::list(Vec::new())));
    assert_eq!(parsed.get("unparsed"), Some(&Value::list(Vec::new())));
    assert_eq!(h.state(app, "again"), files, "the document writes back its own files");
    assert!(h.diagnostics().is_empty());
}

/// A runtime that was not loaded from an archive has no files to read: the
/// readout's default.
#[test]
fn a_runtime_without_an_archive_reads_no_files() {
    let package = package(
        "app",
        &[("screens/app.dsn", "thing app\n  state.derived: { $files = self.data.package.files }\n")],
    );
    let mut h = Harness::launch(&package);
    let app = h.find("screens/app.dsn#app");
    assert_eq!(h.state(app, "files"), Value::record(Record::new()));
}

/// Texts are NFC (05 §2.1), so a `.dsn` file is a text only when its bytes
/// are NFC UTF-8; any other is a file, and every entry keeps its bytes.
#[test]
fn a_dsn_file_is_a_text_only_when_its_bytes_are_one() {
    let decomposed = "thing cafe // cafe\u{301}\n";
    let mut h = launch_files(&[
        ("package.dsn", MANIFEST.as_bytes()),
        ("packages/ui/templates/bad.dsn", b"thing bad \xFF\n"),
        ("packages/ui/templates/cafe.dsn", decomposed.as_bytes()),
        ("screens/app.dsn", b"thing app\n  state.derived: { $files = self.data.package.files }\n"),
    ]);
    let app = h.find("screens/app.dsn#app");
    let files = h.state(app, "files");
    let read = record_of(&files);
    for path in ["packages/ui/templates/bad.dsn", "packages/ui/templates/cafe.dsn"] {
        let Some(Value::File(file)) = read.get(path) else { panic!("{path}: {files:?}") };
        let expected: &[u8] =
            if path.ends_with("bad.dsn") { b"thing bad \xFF\n" } else { decomposed.as_bytes() };
        assert_eq!(file.bytes(), Some(expected), "{path}");
        assert_eq!(file.mime_type(), "");
    }
    assert!(matches!(read.get("package.dsn"), Some(Value::Text(_))));
}
