#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Package documents as values (spec 08 §1–§2): `parse-package`,
//! `format-package` (05 §15.9) and the `file` values they carry.

use std::path::{Path, PathBuf};

#[path = "support/eval_env.rs"]
mod eval_env;
use desen_core::base::archive::archive_folder;
use desen_core::eval::package_map::files_value;
use desen_core::syntax::document::Content;
use eval_env::*;

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// A package folder's archive entries (09 §7.1) as `map<text | file>`.
fn folder_files(path: &str) -> Value {
    let archive = archive_folder(&repo(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let contents: Vec<(String, Content)> = archive
        .into_entries()
        .into_iter()
        .map(|entry| {
            let content = Content::from_bytes(&entry.path, entry.bytes);
            (entry.path, content)
        })
        .collect();
    files_value(&contents)
}

/// `.dsn` texts by path as `map<text | file>`.
fn text_files(files: &[(&str, &str)]) -> Value {
    record(&files.iter().map(|(path, t)| (*path, text(t))).collect::<Vec<_>>())
}

fn field(value: &Value, name: &str) -> Value {
    match value {
        Value::Record(record) => record.get(name).cloned().unwrap_or_else(|| panic!("no field `{name}`")),
        other => panic!("not a record: {other:?}"),
    }
}

fn keys(value: &Value) -> Vec<String> {
    match value {
        Value::Record(record) => record.iter().map(|(k, _)| k.to_string()).collect(),
        other => panic!("not a map: {other:?}"),
    }
}

/// Evaluates `source` with `$name` bound to each value.
fn eval(vars: &[(&str, Value)], source: &str) -> EvalResult<Value> {
    let mut env = FakeEnv::new();
    for (name, value) in vars {
        env.vars.insert(name.to_string(), value.clone());
    }
    run_in(&mut env, source)
}

fn parse_package(files: &Value) -> Value {
    eval(&[("files", files.clone())], "parse-package($files)").unwrap_or_else(|e| panic!("{e:?}"))
}

fn format_package(document: &Value) -> Value {
    eval(&[("document", document.clone())], "format-package($document)").unwrap_or_else(|e| panic!("{e:?}"))
}

fn bytes(value: &Value) -> &[u8] {
    match value {
        Value::Text(text) => text.as_bytes(),
        Value::File(file) => file.bytes(),
        other => panic!("not a text or a file: {other:?}"),
    }
}

/// The first place where `a` and `b` differ, comparing records by their
/// entries in order: the document's field and key order is part of it.
fn difference(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Record(x), Value::Record(y)) => {
            let (xk, yk): (Vec<&str>, Vec<&str>) =
                (x.iter().map(|(k, _)| &**k).collect(), y.iter().map(|(k, _)| &**k).collect());
            if xk != yk {
                return Some(format!("{at}: keys {xk:?}, expected {yk:?}"));
            }
            x.iter().zip(y.iter()).find_map(|((k, v), (_, w))| difference(v, w, &format!("{at}.{k}")))
        }
        (Value::List(x), Value::List(y)) if x.len() == y.len() => {
            x.iter().zip(y.iter()).enumerate().find_map(|(i, (v, w))| difference(v, w, &format!("{at}[{i}]")))
        }
        _ if a == b => None,
        _ => Some(format!("{at}: {a:?}, expected {b:?}")),
    }
}

fn assert_same(actual: &Value, expected: &Value) {
    if let Some(difference) = difference(actual, expected, "document") {
        panic!("{difference}");
    }
}

// ---- The repository's own packages -------------------------------------------------

/// Undoes the identity escapes of 08 §6.1 item 3.
fn unescape(text: &str) -> String {
    [("%2F", "/"), ("%23", "#"), ("%40", "@"), ("%3A", ":"), ("%5B", "["), ("%5D", "]"), ("%25", "%")]
        .iter()
        .fold(text.to_string(), |t, (from, to)| t.replace(from, to))
}

/// Whether `line` is where the node named by `identity` starts (08 §6.3).
fn starts_there(identity: &str, line: &str) -> bool {
    let Some((file, node)) = identity.split_once('#') else { return false };
    let t = line.trim_start();
    if let Some((_, member)) = node.split_once('@') {
        // A key is escaped, so its first `:` starts an entry's name.
        return match member.split_once(':') {
            Some((_, entry)) => line.contains(&unescape(entry)),
            None => t.starts_with(&format!("{}: ", unescape(member))),
        };
    }
    let steps: Vec<&str> = node.split('/').collect();
    let option = |step: &str| step.strip_prefix("option:").map(|name| t.starts_with(&format!("{name}: ")));
    match steps.as_slice() {
        [name] if name.starts_with("page:") => t.starts_with(&format!("page {}", &name[5..])),
        ["manifest"] => t.starts_with("package "),
        ["manifest", "uses"] => t == "uses" || t.starts_with("uses //"),
        ["manifest", "renames"] => t == "renames" || t.starts_with("renames //"),
        ["manifest", step] if step.starts_with("uses:") => t.starts_with(&format!("{}: ", &step[5..])),
        ["manifest", step] if step.starts_with("renames:") => {
            let (kind, from) = step[8..].split_once(':').unwrap_or_default();
            t.starts_with(&format!("{kind} {} -> ", unescape(from)))
        }
        ["manifest", step] => option(step).unwrap_or(false),
        ["file"] => true,
        [first, rest @ ..] if first.starts_with("type:") => match rest {
            [] => t.starts_with(&format!("type {}", &first[5..])),
            ["key"] => t.contains(" key "),
            ["alias"] => t.contains(" = "),
            [step] if step.starts_with("field:") => t.starts_with(&format!("{}: ", &step[6..])),
            _ => false,
        },
        [first, rest @ ..] if first.starts_with("data:") || first.starts_with("action:") => {
            let (word, name) = first.split_once(':').unwrap_or_default();
            match rest {
                [] => t.starts_with(&format!("{word} {name}(")),
                ["result"] => t.contains("): "),
                [step] if step.starts_with("param:") => t.contains(&format!("{}: ", &step[6..])),
                [step] => option(step).unwrap_or(false),
                _ => false,
            }
        }
        [name, rest @ ..] if file.starts_with("variables/") => match rest {
            [] | ["type"] => t.starts_with(&format!("variables {name}: ")),
            ["axis"] => t.starts_with("mode "),
            [entry] => t.starts_with(entry.strip_prefix("entry:").unwrap_or("?")),
            [_, mode] => t.starts_with(&format!("{}: ", mode.strip_prefix("mode:").unwrap_or("?"))),
            _ => false,
        },
        [name, rest @ ..] if file.starts_with("samples/") => match rest {
            [] => t.starts_with(&format!("sample {name}")),
            [step] => option(step).unwrap_or(false),
            _ => false,
        },
        [.., name] => t == format!("thing {name}") || t.starts_with(&format!("thing {name} //")),
        [] => false,
    }
}

/// Checks a line map against the files it maps into: every identity names
/// a line of its file where its node starts, and every `thing` line has one.
fn check_lines(files: &Value, lines: &Value) {
    let Value::Record(lines) = lines else { panic!("lines is not a map") };
    let mut things: std::collections::BTreeMap<String, usize> = Default::default();
    for (identity, place) in lines.iter() {
        let Value::Text(place) = place else { panic!("{identity}: {place:?}") };
        let (path, line) = place.rsplit_once(':').unwrap_or_else(|| panic!("{identity}: {place}"));
        assert!(identity.starts_with(&format!("{path}#")), "{identity} maps to {place}");
        let text = String::from_utf8(bytes(&field(files, path)).to_vec()).unwrap();
        let number: usize = line.parse().unwrap();
        let written = text.lines().nth(number - 1).unwrap_or_else(|| panic!("{identity}: no line {number}"));
        assert!(starts_there(identity, written), "{identity} → {place}: {written:?}");
        if written.trim_start().starts_with("thing ") && !identity.contains('@') {
            *things.entry(path.to_string()).or_default() += 1;
        }
    }
    for (path, content) in match files {
        Value::Record(files) => files.iter().collect::<Vec<_>>(),
        _ => Vec::new(),
    } {
        let written = String::from_utf8_lossy(bytes(content)).to_string();
        let thing_lines = written.lines().filter(|l| l.trim_start().starts_with("thing ")).count();
        assert_eq!(things.get(&**path).copied().unwrap_or(0), thing_lines, "{path}: every thing has a line");
    }
}

/// 05 §15.9, 08 §5.3 item 2: both packages are canonical, so their files
/// come back byte for byte, and the line map points at each node.
#[test]
fn own_packages_come_back_byte_for_byte() {
    for folder in ["../tasks.desen"] {
        let files = folder_files(folder);
        let parsed = parse_package(&files);
        assert_eq!(field(&parsed, "diagnostics"), list(vec![]), "{folder}");
        assert_eq!(field(&parsed, "unparsed"), list(vec![]), "{folder}");
        let formatted = format_package(&field(&parsed, "document"));
        let written = field(&formatted, "files");
        assert_eq!(keys(&written), keys(&files), "{folder}: the same paths in the archive's order");
        for path in keys(&files) {
            assert_eq!(bytes(&field(&written, &path)), bytes(&field(&files, &path)), "{folder}/{path}");
        }
        assert_eq!(written, files, "{folder}");
        let lines = field(&formatted, "lines");
        assert!(keys(&lines).len() > 20, "{folder}");
        check_lines(&written, &lines);
    }
}
