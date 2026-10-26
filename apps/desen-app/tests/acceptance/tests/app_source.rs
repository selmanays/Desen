//! The published App source checks, formats and survives malformed edits.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use desen_core::check::check_files;
use desen_core::diag::Diagnostic;
use desen_core::syntax::document::File;
use desen_core::syntax::{format_file, parse_file, parse_package};
use std::path::{Path, PathBuf};
fn source_root() -> PathBuf {
    std::env::var_os("DESEN_APP_TEST_SOURCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desen.package"))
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
fn the_playground_checks_without_errors() {
    let files = package_files(&source_root());
    let (package, diagnostics) = check_files(&files);
    assert!(package.is_some(), "{}", show(&diagnostics));
    let errors: Vec<Diagnostic> = diagnostics.iter().filter(|d| d.is_error()).cloned().collect();
    assert!(errors.is_empty(), "{}", show(&errors));
    // Warnings are allowed, but the playground has none.
    assert!(diagnostics.is_empty(), "{}", show(&diagnostics));
}

#[test]
fn odd_values_never_panic() {
    let files = package_files(&source_root());
    let odd = [
        "none",
        "?",
        "$x",
        "1",
        "\"a\"",
        "[a]",
        "{}",
        "@x",
        "event",
        "self",
        "{ $a = 1 }",
        "[set $a = 1]",
        "match $x { _: 1 }",
        "$x.y.z(1)",
        "emit x",
        "-1%",
        "#FFFFFF",
        "a.b.c",
        "count()",
    ];
    let mut checked = 0;
    for (index, (path, bytes)) in files.iter().enumerate() {
        let text = String::from_utf8(bytes.clone()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            let Some((head, _)) = line.split_once(": ") else { continue };
            if !head.starts_with("  ") || head.trim_start().starts_with("//") {
                continue;
            }
            // A rotating few values per line keep the test fast.
            for value in (0..4).map(|j| odd[(at + j * 5) % odd.len()]) {
                let mut changed: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
                changed[at] = format!("{head}: {value}");
                let mut all = files.clone();
                all[index] = (path.clone(), (changed.join("\n") + "\n").into_bytes());
                let _ = check_files(&all);
                let _ = desen_core::check::check_value(head.trim(), value);
                checked += 1;
            }
        }
    }
    assert!(checked > 800, "{checked}");
}

#[test]
fn every_app_line_passes_check_value() {
    let packages = vec![("playground", package_files(&source_root()))];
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
    assert!(lines > 1000, "{lines}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn check_canonical(path: &str, text: &str) -> Result<(), String> {
    let (file, diagnostics) = parse_file(path, text.as_bytes());
    let Some(file) = file else {
        return Err(format!("{path}: does not parse: {diagnostics:#?}"));
    };
    let Some(printed) = format_file(&file) else {
        return Err(format!("{path}: has no canonical text"));
    };
    if printed != text {
        return Err(format!("{path}: not canonical\n{}", first_difference(text, &printed)));
    }
    let (again, diagnostics) = parse_file(path, printed.as_bytes());
    let again: File =
        again.ok_or_else(|| format!("{path}: printed text does not parse: {diagnostics:#?}"))?;
    if again != file {
        return Err(format!("{path}: parse(fmt(t)) != parse(t)"));
    }
    Ok(())
}

fn first_difference(expected: &str, actual: &str) -> String {
    for (i, (e, a)) in expected.lines().zip(actual.lines()).enumerate() {
        if e != a {
            return format!("line {}:\n  source:  {e:?}\n  printed: {a:?}", i + 1);
        }
    }
    format!(
        "line counts differ: source {} printed {}\n--- printed tail:\n{}",
        expected.lines().count(),
        actual.lines().count(),
        actual.lines().rev().take(5).collect::<Vec<_>>().join("\n")
    )
}

fn playground_files() -> Vec<(String, String)> {
    let root = source_root();
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "dsn") {
                let relative = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                files.push((relative, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

#[test]
fn playground_is_canonical() {
    let files = playground_files();
    assert!(files.len() >= 7);
    let failures: Vec<String> =
        files.iter().filter_map(|(path, text)| check_canonical(path, text).err()).collect();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn playground_parses_as_a_package() {
    let files: Vec<(String, Vec<u8>)> =
        playground_files().into_iter().map(|(p, t)| (p, t.into_bytes())).collect();
    let expected_templates = files.iter().filter(|(path, _)| path.starts_with("templates/")).count();
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let package = package.unwrap();
    assert_eq!(package.manifest.owner, "desen");
    assert_eq!(package.pages.len(), 4);
    assert_eq!(package.templates.len(), expected_templates);
    assert_eq!(package.screens().count(), 4);
    assert_eq!(package.templates().count(), expected_templates);
    let printed = desen_core::syntax::format_package(&package);
    assert_eq!(printed.len(), files.len());
    for ((path, text), (source_path, source)) in printed.iter().zip(&files) {
        assert_eq!(path, source_path);
        assert_eq!(text.as_bytes(), source.as_slice(), "{path}");
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

fn corpus() -> Vec<(String, String)> {
    let root = source_root();
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "dsn") {
                let relative = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                files.push((relative, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

#[test]
fn mutated_texts_never_panic_and_round_trip() {
    let corpus = corpus();
    let seed = std::env::var("DESEN_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x0BAD_5EED);
    let mut rng = Rng(seed);
    const INSERTS: [&[u8]; 16] = [
        b" ", b"\n", b"  ", b"-", b"//", b"\"", b"{", b"}", b"[", b"]", b"(", b")", b"$", b"?", b"\t",
        b"\xFF",
    ];
    let mut parsed_count = 0;
    let count = std::env::var("DESEN_COUNT").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    for n in 0..count {
        let (path, text) = &corpus[n % corpus.len()];
        let mut bytes = text.as_bytes().to_vec();
        for _ in 0..1 + rng.below(3) {
            if bytes.is_empty() {
                break;
            }
            let at = rng.below(bytes.len());
            match rng.below(4) {
                0 => {
                    bytes.remove(at);
                }
                1 => {
                    let insert = rng.pick(&INSERTS);
                    bytes.splice(at..at, insert.iter().copied());
                }
                2 => bytes[at] = rng.next() as u8,
                _ => {
                    let end = (at + rng.below(40)).min(bytes.len());
                    let chunk: Vec<u8> = bytes[at..end].to_vec();
                    let to = rng.below(bytes.len());
                    bytes.splice(to..to, chunk);
                }
            }
        }
        let (file, diagnostics) = parse_file(path, &bytes);
        match file {
            None => assert_eq!(diagnostics.len(), 1),
            Some(file) => {
                parsed_count += 1;
                let text = format_file(&file)
                    .unwrap_or_else(|| panic!("mutant {n} of {path} parses but has no text"));
                let (again, d) = parse_file(path, text.as_bytes());
                let again = again
                    .unwrap_or_else(|| panic!("mutant {n}: printed text does not parse\n{text}\n{d:#?}"));
                assert!(again == file, "mutant {n} of {path}: parse(fmt(t)) != parse(t)\n{text}");
                assert_eq!(format_file(&again).as_deref(), Some(text.as_str()));
            }
        }
    }
    assert!(parsed_count > 100, "only {parsed_count} mutants parsed");
}
