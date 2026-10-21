//! The Playground version 2 trial files under `apps/trials/` (apps/desen-app/docs/version-2.md): every `.dsn` is
//! canonical (08 §5.3), every package parses and none takes the
//! playground's id, and the Tasks trial's bindings files follow 04 §11.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use desen_core::base::json::{self, Json};
use desen_core::syntax::document::{File, Package};
use desen_core::syntax::{format_file, parse_file, parse_package};
use desen_core::value::Value;

fn trials() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Authored `.dsn` files under `dir`, skipping hidden/build entries: relative path
/// with `/` separators, and bytes; sorted.
fn files_under(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        for entry in std::fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))
                || path == trials().join("target")
                || path == trials().join("tests/target")
            {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|extension| extension == "dsn") {
                let relative = path.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
                files.push((relative, std::fs::read(&path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

/// Asserts fmt(t) == t and parse(fmt(t)) == parse(t); returns the problem.
fn check_canonical(path: &str, text: &[u8]) -> Result<(), String> {
    let (file, diagnostics) = parse_file(path, text);
    let Some(file) = file else {
        return Err(format!("{path}: does not parse: {diagnostics:#?}"));
    };
    let Some(printed) = format_file(&file) else {
        return Err(format!("{path}: has no canonical text"));
    };
    if printed.as_bytes() != text {
        let source = String::from_utf8_lossy(text);
        let line = source.lines().zip(printed.lines()).position(|(a, b)| a != b);
        return Err(format!("{path}: not canonical (first difference at line {:?})", line.map(|l| l + 1)));
    }
    let (again, diagnostics) = parse_file(path, printed.as_bytes());
    let again: File =
        again.ok_or_else(|| format!("{path}: printed text does not parse: {diagnostics:#?}"))?;
    if again != file {
        return Err(format!("{path}: parse(fmt(t)) != parse(t)"));
    }
    Ok(())
}

/// The package folders under `apps/trials/`: every folder holding `package.dsn`.
fn trial_packages() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = files_under(&trials())
        .into_iter()
        .filter_map(|(path, _)| path.strip_suffix("package.dsn").map(|dir| trials().join(dir)))
        .collect();
    found.sort();
    found
}

/// A package's `.dsn` files, with paths relative to the package folder: a
/// file's grammar comes from that path (01 §6.2).
fn dsn_files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    files_under(dir).into_iter().filter(|(path, _)| path.ends_with(".dsn")).collect()
}

/// Every `.dsn` file under `apps/trials/` belongs to a package and reads back
/// byte for byte (the round-trip rule of docs/engineering.md).
#[test]
fn every_trial_dsn_file_is_canonical() {
    let mut checked = 0;
    let mut failures = Vec::new();
    for dir in trial_packages() {
        for (path, text) in dsn_files(&dir) {
            checked += 1;
            if let Err(problem) = check_canonical(&path, &text) {
                failures.push(format!("{}: {problem}", dir.display()));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    let all = files_under(&trials()).into_iter().filter(|(path, _)| path.ends_with(".dsn")).count();
    assert_eq!(checked, all, "every .dsn file under apps/trials/ is in a package folder");
    assert!(checked >= 3, "found {checked} .dsn files");
}

fn package_at(dir: &Path) -> Package {
    let (package, diagnostics) = parse_package(&dsn_files(dir));
    assert!(diagnostics.is_empty(), "{}: {diagnostics:#?}", dir.display());
    package.unwrap()
}

fn id(package: &Package) -> String {
    format!("{}/{}", package.manifest.owner, package.manifest.name)
}

/// A trial package never shares the playground's storage addresses
/// (04 §3.2): the id `desen/playground` is refused.
#[test]
fn no_trial_package_takes_the_playgrounds_id() {
    let packages = trial_packages();
    assert!(!packages.is_empty());
    for dir in &packages {
        assert_ne!(id(&package_at(dir)), "desen/playground", "{}", dir.display());
    }
    let tasks = package_at(&trials().join("tasks.desen"));
    assert_eq!(id(&tasks), "desen/tasks-trial");
    assert!(tasks.samples.is_empty(), "the answer key is what the editor writes: no samples");
}

// ---- bindings.json (04 §11) ---------------------------------------------------------------------

const TOP_LEVEL: &[&str] = &[
    "desen",
    "package",
    "api",
    "headers",
    "credentials",
    "cookies",
    "timeout",
    "fields",
    "media",
    "data",
    "actions",
];
const METHODS: &[&str] = &["get", "post", "put", "patch", "delete"];
const ENTRY_KEYS: &[&str] = &[
    "get",
    "post",
    "put",
    "patch",
    "delete",
    "params",
    "body",
    "fields",
    "result",
    "stream",
    "page",
    "errors",
    "refreshes",
    "store",
    "clear",
];
const ACTION_ONLY: &[&str] = &["refreshes", "store", "clear"];

fn members(object: &Json) -> &[(String, Json)] {
    match object {
        Json::Object(members) => members,
        _ => &[],
    }
}

/// An `http` URL only for the loopback hosts, otherwise `https` (D4512).
fn url_problem(url: &str) -> Option<String> {
    if url.starts_with("https://") {
        return None;
    }
    let loopback = url.strip_prefix("http://").is_some_and(|rest| {
        let authority = rest.split('/').next().unwrap_or("");
        let host = if authority.starts_with('[') {
            authority.split_inclusive(']').next().unwrap_or("")
        } else {
            authority.split(':').next().unwrap_or("")
        };
        ["localhost", "127.0.0.1", "[::1]"].contains(&host)
    });
    (!loopback).then(|| format!("`{url}`: http is only for localhost, 127.0.0.1 and [::1] (D4512)"))
}

/// RFC 6901: empty, or `/`-separated tokens where `~` is `~0` or `~1` (D4513).
fn pointer_ok(pointer: &str) -> bool {
    (pointer.is_empty() || pointer.starts_with('/'))
        && pointer.split('~').skip(1).all(|after| after.starts_with('0') || after.starts_with('1'))
}

/// The error kinds a contract member declares in its `errors` option.
fn declared_errors(member: &desen_core::syntax::document::MemberDecl) -> Vec<String> {
    let Some((_, errors)) = member.options.iter().find(|(name, _)| name == "errors") else {
        return Vec::new();
    };
    match &errors.value {
        Value::List(items) => items
            .iter()
            .map(|item| match item {
                Value::Symbol(symbol) => symbol.to_string(),
                other => panic!("an error kind is a symbol: {other:?}"),
            })
            .collect(),
        other => panic!("`errors` is a list: {other:?}"),
    }
}

/// What a bindings file breaks of 04 §11 for `package`'s contract, with
/// the deploy check's rule that every contract member has an entry (§13).
/// It covers the keys the Tasks contract can use; stage A7's deploy check
/// (D4501–D4513) replaces it.
fn bindings_problems(text: &str, package: &Package) -> Vec<String> {
    let bindings = match json::parse(text) {
        Ok(bindings) => bindings,
        Err(e) => return vec![format!("not JSON: {e:?} (D4501)")],
    };
    let mut problems = Vec::new();
    for (key, _) in members(&bindings) {
        if !TOP_LEVEL.contains(&key.as_str()) {
            problems.push(format!("unknown top-level key `{key}` (D4501)"));
        }
    }
    if bindings.get("desen") != Some(&Json::Number(1.0)) {
        problems.push("`desen` is not 1 (D4501)".into());
    }
    if bindings.get("package") != Some(&Json::String(id(package))) {
        problems.push(format!("`package` is not `{}` (D4502)", id(package)));
    }
    let api = match bindings.get("api") {
        Some(Json::String(api)) => {
            problems.extend(url_problem(api));
            true
        }
        Some(_) => {
            problems.push("`api` is not a text (D4501)".into());
            true
        }
        None => false,
    };
    let contract = package.contract.as_ref().expect("a contract");
    let data: Vec<&str> = contract.data.iter().map(|m| m.name.as_str()).collect();
    for (section, list) in [("data", &contract.data), ("actions", &contract.actions)] {
        let entries = bindings.get(section).map(members).unwrap_or_default();
        for member in list.iter() {
            if !entries.iter().any(|(name, _)| *name == member.name) {
                problems.push(format!("no `{section}` entry for `{}` (D4503)", member.name));
            }
        }
        for (name, entry) in entries {
            let Some(member) = list.iter().find(|m| m.name == *name) else {
                let other = if section == "data" { &contract.actions } else { &contract.data };
                if other.iter().any(|m| m.name == *name) {
                    problems.push(format!("`{name}` is in the wrong section `{section}` (D4504)"));
                }
                continue;
            };
            let at = format!("{section}.{name}");
            let keys: Vec<&str> = members(entry).iter().map(|(k, _)| k.as_str()).collect();
            for key in &keys {
                if !ENTRY_KEYS.contains(key) || (section == "data" && ACTION_ONLY.contains(key)) {
                    problems.push(format!("{at}: key `{key}` does not belong here (D4501)"));
                }
                if ["page", "stream"].contains(key) {
                    problems.push(format!("{at}: `{key}` needs a paginated or stream member (D4506, D4507)"));
                }
            }
            let methods: Vec<&&str> = keys.iter().filter(|k| METHODS.contains(k)).collect();
            if methods.len() != 1 {
                problems.push(format!("{at}: not exactly one method key (D4501)"));
            }
            for method in methods {
                match entry.get(method) {
                    Some(Json::String(url)) if url.starts_with('/') && api => {}
                    Some(Json::String(url)) if url.contains("://") => problems.extend(url_problem(url)),
                    _ => {
                        problems.push(format!("{at}: `{method}` is not a path under `api` or a URL (D4501)"))
                    }
                }
            }
            match entry.get("result") {
                None => {}
                Some(Json::String(pointer)) if pointer_ok(pointer) => {}
                Some(_) => problems.push(format!("{at}: `result` is not a JSON Pointer (D4513)")),
            }
            let declared = declared_errors(member);
            let errors = entry.get("errors").map(members).unwrap_or_default();
            let mut statuses = Vec::new();
            for (kind, list) in errors {
                if !declared.contains(kind) {
                    problems.push(format!("{at}: `{kind}` is not a declared error kind (D4509)"));
                }
                let Json::Array(list) = list else {
                    problems.push(format!("{at}: errors.{kind} is not a list (D4509)"));
                    continue;
                };
                for status in list {
                    match status {
                        Json::Number(n) if n.fract() == 0.0 && (100.0..=599.0).contains(n) => {
                            if statuses.contains(n) {
                                problems.push(format!("{at}: status {n} appears twice (D4509)"));
                            }
                            statuses.push(*n);
                        }
                        _ => problems.push(format!("{at}: errors.{kind} has a bad status (D4509)")),
                    }
                }
            }
            for kind in &declared {
                if !errors
                    .iter()
                    .any(|(k, list)| k == kind && matches!(list, Json::Array(l) if !l.is_empty()))
                {
                    problems.push(format!("{at}: `{kind}` has no statuses (D4509)"));
                }
            }
            match entry.get("refreshes") {
                None => {}
                Some(Json::Array(names)) => {
                    for refreshed in names {
                        if !matches!(refreshed, Json::String(n) if data.contains(&n.as_str())) {
                            problems
                                .push(format!("{at}: refreshes {refreshed:?}, not a data member (D4510)"));
                        }
                    }
                }
                Some(_) => problems.push(format!("{at}: `refreshes` is not a list (D4510)")),
            }
        }
    }
    problems
}

fn tasks_bindings(name: &str) -> String {
    std::fs::read_to_string(trials().join(name)).unwrap()
}

#[test]
fn the_tasks_bindings_files_follow_the_bindings_rules() {
    let package = package_at(&trials().join("tasks.desen"));
    for name in ["bindings.json", "bindings-alt.json"] {
        assert_eq!(bindings_problems(&tasks_bindings(name), &package), Vec::<String>::new(), "{name}");
        assert!(
            !trials().join("tasks.desen").join(name).exists(),
            "{name} stays outside the package (D6001)"
        );
    }
    // The swap changes only where the list is and which status means duplicate.
    let main = json::parse(&tasks_bindings("bindings.json")).unwrap();
    let alt = json::parse(&tasks_bindings("bindings-alt.json")).unwrap();
    assert_eq!(
        main.get("data").unwrap().get("tasks").unwrap().get("result"),
        Some(&Json::String("/data".into()))
    );
    assert_eq!(alt.get("data").unwrap().get("tasks").unwrap().get("result"), None);
    let duplicate = |b: &Json| b.get("actions")?.get("createTask")?.get("errors")?.get("duplicate").cloned();
    assert_eq!(duplicate(&main), Some(Json::Array(vec![Json::Number(409.0)])));
    assert_eq!(duplicate(&alt), Some(Json::Array(vec![Json::Number(400.0)])));
}

/// The rules above are not vacuous: each broken copy is caught.
#[test]
fn broken_bindings_are_caught() {
    let package = package_at(&trials().join("tasks.desen"));
    let good = tasks_bindings("bindings.json");
    for (from, to, code) in [
        ("\"desen/tasks-trial\"", "\"desen/playground\"", "D4502"),
        ("\"http://127.0.0.1:8787/api\"", "\"http://example.com/api\"", "D4512"),
        ("\"duplicate\": [409]", "\"duplicate\": []", "D4509"),
        ("\"duplicate\": [409]", "\"conflict\": [409]", "D4509"),
        ("\"refreshes\": [\"tasks\"]", "\"refreshes\": [\"createTask\"]", "D4510"),
        ("\"result\": \"/data\"", "\"result\": \"data\"", "D4513"),
        ("\"get\": \"/tasks\"", "\"get\": \"/tasks\", \"post\": \"/tasks\"", "D4501"),
        ("\"tasks\": {", "\"taskz\": {", "D4503"),
        ("\"desen\": 1", "\"desen\": 1, \"extra\": true", "D4501"),
    ] {
        assert!(good.contains(from), "{from}");
        let broken = good.replacen(from, to, 1);
        let problems = bindings_problems(&broken, &package);
        assert!(problems.iter().any(|p| p.contains(code)), "{to}: expected {code}, got {problems:#?}");
    }
}
