//! C1': the package a run leaves against K, byte for byte, notes aside.

use super::oracle::Files;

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
