//! C1': the package a run leaves against K, byte for byte, notes aside.

use desen_core::syntax::document::Content;
use desen_core::value::Value;

use super::notes::Stripped;
use super::oracle::{self, Files};

/// `format-package(document).files` against
/// `format-package(strip-notes(parse-package(K).document)).files`: the
/// same paths, each with the same bytes. Also gives the notes stripped.
pub fn c1(document: &Value, key: Vec<(String, Content)>) -> (Result<(), String>, Vec<Stripped>) {
    let (expected, stripped) = oracle::expected(key);
    (same(&oracle::format_package(document), &expected), stripped)
}

/// Whether two packages' files are the same, else where they first differ.
pub fn same(actual: &Files, expected: &Files) -> Result<(), String> {
    if !expected.contains_key("package.dsn") {
        return Err("K has no package.dsn".into());
    }
    let paths = |f: &Files| f.keys().cloned().collect::<Vec<_>>();
    if paths(actual) != paths(expected) {
        return Err(format!("the files {:?}, K has {:?}", paths(actual), paths(expected)));
    }
    for (path, bytes) in expected {
        let got = &actual[path];
        if got != bytes {
            let (got, want) = (String::from_utf8_lossy(got), String::from_utf8_lossy(bytes));
            // The first line that differs, or the first past the shorter.
            let line = got
                .lines()
                .zip(want.lines())
                .position(|(a, b)| a != b)
                .unwrap_or(got.lines().count().min(want.lines().count()));
            return Err(format!(
                "{path} differs at line {}:\n  rebuilt: {:?}\n  K:       {:?}",
                line + 1,
                got.lines().nth(line),
                want.lines().nth(line)
            ));
        }
    }
    Ok(())
}
