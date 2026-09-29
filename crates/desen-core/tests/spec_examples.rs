//! Check every Desen source fence in the normative spec and language overview.
//! A fence declares its file/wrapper and only the context the excerpt omits.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use desen_core::check::check_files;

struct Example {
    source: String,
    line: usize,
    text: String,
    fields: BTreeMap<String, String>,
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn markdown_files(path: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            markdown_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

fn examples() -> BTreeMap<String, Example> {
    let root = repo();
    let mut paths = vec![root.join("docs/language.md")];
    markdown_files(&root.join("docs/language"), &mut paths);
    paths.sort();
    let mut result = BTreeMap::new();
    for path in paths {
        let source = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(path).unwrap();
        let lines: Vec<_> = text.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            let opening = lines[i].trim_start();
            let indent = lines[i].len() - opening.len();
            let Some(marker @ (b'`' | b'~')) = opening.as_bytes().first().copied() else {
                i += 1;
                continue;
            };
            let width = opening.bytes().take_while(|&byte| byte == marker).count();
            if width < 3 {
                i += 1;
                continue;
            }
            let info = &opening[width..];
            let line = i + 1;
            i += 1;
            let start = i;
            while i < lines.len() {
                let closing = lines[i].trim();
                if closing.len() >= width && closing.bytes().all(|byte| byte == marker) {
                    break;
                }
                i += 1;
            }
            assert!(i < lines.len(), "{source}:{line}: unclosed fence");
            // Markdown list indentation is outside the Desen source. Remove
            // only the opening fence's indentation, preserving nested DSL lines.
            let body = lines[start..i]
                .iter()
                .map(|line| {
                    let remove = line.bytes().take_while(|&byte| byte == b' ').count().min(indent);
                    &line[remove..]
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            i += 1;
            let mut words = info.split_whitespace();
            match words.next() {
                Some("text" | "ebnf" | "json") => continue,
                Some("dsn") => {}
                other => {
                    panic!("{source}:{line}: classify every fence as dsn, text, ebnf or json, got {other:?}")
                }
            }
            let fields: BTreeMap<String, String> = words
                .map(|word| {
                    let (key, value) = word.split_once('=').expect("fence metadata key=value");
                    assert!(
                        ["id", "file", "wrap", "scope", "fixture", "include", "expect"].contains(&key),
                        "unknown field {key}"
                    );
                    (key.to_string(), value.to_string())
                })
                .collect();
            let id = fields.get("id").expect("every example has an id").clone();
            assert!(
                result
                    .insert(id.clone(), Example { source: source.clone(), line, text: body, fields })
                    .is_none(),
                "duplicate example {id}"
            );
        }
    }
    result
}

fn insert_file(files: &mut BTreeMap<String, Vec<u8>>, path: String, text: String) {
    if matches!(path.as_str(), "types.dsn" | "contract.dsn") {
        files.entry(path).or_default().extend_from_slice(text.as_bytes());
    } else {
        assert!(files.insert(path.clone(), text.into_bytes()).is_none(), "duplicate fixture file {path}");
    }
}

fn assemble(
    id: &str,
    all: &BTreeMap<String, Example>,
    seen: &mut BTreeSet<String>,
    files: &mut BTreeMap<String, Vec<u8>>,
) {
    if !seen.insert(id.to_string()) {
        return;
    }
    let e = all.get(id).unwrap_or_else(|| panic!("unknown included example {id}"));
    if let Some(imports) = e.fields.get("include") {
        for import in imports.split(',') {
            assemble(import, all, seen, files);
        }
    }
    if let Some(fixtures) = e.fields.get("fixture") {
        for name in fixtures.split(',') {
            if !seen.insert(format!("fixture:{name}")) {
                continue;
            }
            let root = repo().join("crates/desen-core/tests/fixtures/spec").join(name);
            let mut paths = vec![root.clone()];
            while let Some(path) = paths.pop() {
                if path.is_dir() {
                    for child in std::fs::read_dir(&path).unwrap() {
                        paths.push(child.unwrap().path());
                    }
                } else {
                    let relative = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                    insert_file(files, relative, std::fs::read_to_string(path).unwrap());
                }
            }
        }
    }
    assert!(
        !e.fields.contains_key("scope")
            || matches!(
                e.fields.get("wrap").map(String::as_str),
                Some("child" | "properties" | "template-properties")
            ),
        "{id}: scope needs a thing wrapper"
    );
    let scope = e
        .fields
        .get("scope")
        .map(|name| {
            std::fs::read_to_string(
                repo().join("crates/desen-core/tests/fixtures/spec-scopes").join(format!("{name}.dsn")),
            )
            .unwrap()
        })
        .unwrap_or_default();
    let indented = |text: &str| text.lines().map(|line| format!("  {line}\n")).collect::<String>();
    let text = match e.fields.get("wrap").map(String::as_str) {
        None => e.text.clone(),
        Some("child") => format!(
            "page fixture\n\nthing fixture\n  structure.screen: true\n{}\n{}",
            indented(&scope),
            indented(&e.text)
        ),
        Some("properties") => format!(
            "page fixture\n\nthing fixture\n  structure.screen: true\n{}{}",
            indented(&scope),
            indented(&e.text)
        ),
        Some("template-properties") => {
            let file = e.fields.get("file").expect("template fragment file");
            let name = file
                .strip_prefix("templates/")
                .and_then(|s| s.strip_suffix(".dsn"))
                .expect("template properties require templates/<name>.dsn");
            format!("thing {name}\n  structure.template: true\n{}{}", indented(&scope), indented(&e.text))
        }
        Some("type") => format!("type Example = {}", e.text),
        Some(other) => panic!("unknown wrapper {other}"),
    };
    insert_file(files, e.fields.get("file").expect("example file").clone(), text);
}

#[test]
fn normative_desen_examples_pass_the_real_checker() {
    let examples = examples();
    assert!(examples.len() >= 99, "expected all Desen examples, got {}", examples.len());
    let mut failures = Vec::new();
    for (id, e) in &examples {
        let mut files = BTreeMap::new();
        assemble(id, &examples, &mut BTreeSet::new(), &mut files);
        files.entry("package.dsn".to_string()).or_insert_with(|| {
            b"desen 1\n\npackage spec/example\n  version: \"1.0.0\"\n  engine: \"1.0\"\n".to_vec()
        });
        let (_, diagnostics) = check_files(&files.into_iter().collect::<Vec<_>>());
        let actual: BTreeSet<_> = diagnostics.iter().filter(|d| d.is_error()).map(|d| d.code).collect();
        let expected: BTreeSet<_> =
            e.fields.get("expect").map(|v| v.split(',').collect()).unwrap_or_default();
        if actual != expected {
            failures.push(format!(
                "{}:{} ({id}) expected {expected:?}, got {actual:?}\n{}",
                e.source,
                e.line,
                diagnostics
                    .iter()
                    .map(|d| format!("{} {:?}: {} {}", d.file, d.location, d.code, d.message))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} examples fail:\n{}",
        failures.len(),
        examples.len(),
        failures.join("\n\n")
    );
}
