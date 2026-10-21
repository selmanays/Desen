#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use desen_core::check::check_files;
use desen_core::diag::Diagnostic;
use std::path::{Path, PathBuf};
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}
fn package_files(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "dsn") {
                let relative = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                files.push((relative, std::fs::read(&path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

fn show(diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .map(|d| {
            let place = d.location.map_or(String::new(), |l| format!("{}:{}", l.line, l.column));
            format!("{}:{place}: {:?} {} {}", d.file, d.severity, d.code, d.message)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn every_trial_line_passes_check_value() {
    let packages = vec![("tasks", package_files(&repo().join("tasks.desen")))];
    let mut lines = 0;
    let mut failures = Vec::new();
    for (name, files) in packages {
        let (package, diagnostics) = check_files(&files);
        let clean = !diagnostics.iter().any(Diagnostic::is_error);
        // The playground and the trial check clean; a sample may not.
        assert!(clean, "{name}:\n{}", show(&diagnostics));
        let Some(package) = package.filter(|_| clean) else { continue };
        for (file, tree) in package.source_trees() {
            for thing in &tree.things {
                let members = thing.arguments.iter().map(|(k, m)| (k.as_str(), m));
                for (key, member) in members.chain(thing.properties.iter().map(|(k, m)| (k.as_str(), m))) {
                    let text = desen_core::syntax::format_value(key, &member.value, true).unwrap();
                    let checked = desen_core::check::check_value(key, &text);
                    if checked.has_errors() {
                        failures.push(format!(
                            "{name} {file} {}@{key}: {text}\n{}",
                            thing.name,
                            show(&checked.diagnostics)
                        ));
                    }
                    lines += 1;
                }
            }
        }
    }
    assert!(lines > 40, "{lines}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
