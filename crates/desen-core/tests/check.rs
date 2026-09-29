//! The checker over the repository's packages: the playground checks with
//! no error, and every docs/samples package is checked (spec 10, mvp.md).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

use std::path::{Path, PathBuf};

use desen_core::check::check_files;
use desen_core::diag::Diagnostic;

/// A sample page and its files.
type Sample = (String, Vec<(String, Vec<u8>)>);

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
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
    let files = package_files(&repo().join("playground.desen"));
    let (package, diagnostics) = check_files(&files);
    assert!(package.is_some(), "{}", show(&diagnostics));
    let errors: Vec<Diagnostic> = diagnostics.iter().filter(|d| d.is_error()).cloned().collect();
    assert!(errors.is_empty(), "{}", show(&errors));
    // Warnings are allowed, but the playground has none.
    assert!(diagnostics.is_empty(), "{}", show(&diagnostics));
}

/// Odd values in every line of the playground never make the checker
/// panic, and check-value takes every one of them for every key.
#[test]
fn odd_values_never_panic() {
    let files = package_files(&repo().join("playground.desen"));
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

/// `check-value` defers only what depends on a name (05 §15.9): every
/// line of a package that checks without errors, the playground, the
/// trial and every such sample, checks with no error as its own value.
#[test]
fn every_line_of_a_valid_package_passes_check_value() {
    let mut packages = vec![
        ("playground".to_string(), package_files(&repo().join("playground.desen"))),
        ("tasks".to_string(), package_files(&repo().join("trials/tasks/tasks.desen"))),
    ];
    let mut samples = sample_packages(&repo().join("docs/samples"));
    complete(&mut samples);
    packages.extend(samples);
    let mut lines = 0;
    let mut failures = Vec::new();
    for (index, (name, files)) in packages.into_iter().enumerate() {
        let (package, diagnostics) = check_files(&files);
        let clean = !diagnostics.iter().any(Diagnostic::is_error);
        // The playground and the trial check clean; a sample may not.
        assert!(index > 1 || clean, "{name}:\n{}", show(&diagnostics));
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

#[test]
fn all_documented_sample_packages_pass_the_checker() {
    let mut samples = sample_packages(&repo().join("docs/samples"));
    complete(&mut samples);
    assert!(!samples.is_empty());
    let mut failures = Vec::new();
    for (name, files) in samples {
        let (_, diagnostics) = check_files(&files);
        if diagnostics.iter().any(Diagnostic::is_error) {
            failures.push(format!("{name}:\n{}", show(&diagnostics)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The `.dsn` blocks of each sample page with the files they name (the
/// block conventions of tests/roundtrip.rs); a later block of a path wins.
fn sample_packages(dir: &Path) -> Vec<Sample> {
    let mut pages: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "md") && !p.ends_with("README.md"))
        .collect();
    pages.sort();
    let mut out = Vec::new();
    for page in pages {
        let content = std::fs::read_to_string(&page).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let mut heading = String::new();
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i];
            if line.starts_with('#') {
                heading = line.to_string();
            }
            let fence_len = line.chars().take_while(|&c| c == '`').count();
            if fence_len >= 3 {
                let info = &line[fence_len..];
                let fence = &line[..fence_len];
                let start = i + 1;
                let mut end = start;
                while end < lines.len() && lines[end] != fence {
                    end += 1;
                }
                let body = &lines[start..end.min(lines.len())];
                i = end + 1;
                if !info.trim().is_empty() {
                    continue;
                }
                let first = body.iter().find(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//"));
                let Some(first) = first else { continue };
                if first.starts_with(' ') {
                    continue;
                }
                let word = first.split_whitespace().next().unwrap_or("");
                if let Some(path) = block_path(&heading, word, first) {
                    let mut text = body.join("\n");
                    text.push('\n');
                    files.retain(|(p, _)| *p != path);
                    files.push((path, text.into_bytes()));
                }
                continue;
            }
            i += 1;
        }
        out.push((page.file_name().unwrap().to_string_lossy().to_string(), files));
    }
    out
}

fn block_path(heading: &str, first_word: &str, first_line: &str) -> Option<String> {
    let named = heading
        .split(|c: char| c == '`' || c.is_whitespace())
        .find(|w| w.ends_with(".dsn"))
        .map(|w| w.to_string());
    let folder = match first_word {
        "desen" => return Some("package.dsn".to_string()),
        "type" | "data" | "action" => return Some(named.unwrap_or_else(|| "contract.dsn".to_string())),
        "variables" => "variables",
        "sample" => "samples",
        "thing" => "templates",
        "page" => "pages",
        _ => return None,
    };
    if let Some(named) = named
        && named.contains('/')
    {
        return Some(named);
    }
    let name = first_line.split_whitespace().nth(1)?.trim_end_matches(':');
    Some(format!("{folder}/{name}.dsn"))
}

/// Samples use each other's templates (the chat sample uses them all) and
/// some show no manifest: a sample takes the templates it names from the
/// other pages, and a library manifest when it has none.
fn complete(samples: &mut [Sample]) {
    let all: Vec<(String, Vec<u8>)> = samples
        .iter()
        .flat_map(|(_, files)| {
            files
                .iter()
                .filter(|(p, _)| {
                    p.starts_with("pages/") || p.starts_with("templates/") || p.starts_with("variables/")
                })
                .cloned()
        })
        .collect();
    let templates: std::collections::BTreeMap<String, String> = all
        .iter()
        .filter(|(path, _)| path.starts_with("templates/"))
        .flat_map(|(path, bytes)| {
            let (file, _) = desen_core::syntax::parse_file(path, bytes);
            let trees = match file {
                Some(desen_core::syntax::document::File::Thing(tree)) => vec![tree],
                _ => Vec::new(),
            };
            trees
                .into_iter()
                .filter_map(|tree| {
                    let root = tree.root()?;
                    (root.property("structure.template")?.value == desen_core::value::Value::Boolean(true))
                        .then(|| (root.name.clone(), path.clone()))
                })
                .collect::<Vec<_>>()
        })
        .collect();
    for (page, files) in samples.iter_mut() {
        loop {
            let mut wanted: Vec<String> = Vec::new();
            let mut want = |path: String, files: &[(String, Vec<u8>)]| {
                if !files.iter().any(|(p, _)| *p == path) && !wanted.contains(&path) {
                    wanted.push(path);
                }
            };
            for (_, text) in files.iter() {
                let text = String::from_utf8_lossy(text);
                for line in text.lines() {
                    if let Some(name) = line.trim().strip_prefix("structure.instance: ")
                        && let Some(path) = templates.get(name)
                    {
                        want(path.clone(), files);
                    }
                }
                for part in text.split("var(").skip(1) {
                    if let Some((collection, _)) = part.split_once('.') {
                        want(format!("variables/{collection}.dsn"), files);
                    }
                }
            }
            let mut found: Vec<(String, Vec<u8>)> =
                all.iter().filter(|(p, _)| wanted.contains(p)).cloned().collect();
            found.sort_by(|a, b| a.0.cmp(&b.0));
            found.dedup_by(|a, b| a.0 == b.0);
            if found.is_empty() {
                break;
            }
            files.extend(found);
        }
        if !files.iter().any(|(p, _)| p == "package.dsn") {
            let name = page.trim_end_matches(".md");
            let manifest =
                format!("desen 1\n\npackage samples/{name}\n  version: \"0.0.0\"\n  engine: \"1.0\"\n");
            files.push(("package.dsn".to_string(), manifest.into_bytes()));
        }
    }
}

/// Every sample assembles into a package and checks without panicking; the
/// diagnostics are printed for review (`cargo test -- --nocapture`).
#[test]
fn every_sample_package_is_checked() {
    let mut samples = sample_packages(&repo().join("docs/samples"));
    assert!(samples.len() >= 5);
    complete(&mut samples);
    for (page, files) in samples {
        let (_, diagnostics) = check_files(&files);
        println!("== {page}: {} files, {} diagnostics", files.len(), diagnostics.len());
        println!("{}", show(&diagnostics));
    }
}

/// The codes of a small package whose `types.dsn` is `types` (none when
/// empty) and whose entry screen `home` has the lines `body`.
fn package_codes(types: &str, body: &str) -> Vec<&'static str> {
    let manifest = "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
    let home = format!("thing home\n{body}");
    let files: Vec<(String, Vec<u8>)> =
        [("package.dsn", manifest), ("screens/home.dsn", home.as_str()), ("types.dsn", types)]
            .iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
            .collect();
    check_files(&files).1.iter().map(|d| d.code).collect()
}

/// A named union member is classified by what the name stands for, since
/// named types are structural (05 §3.2 item 2, §3.3 item 4).
#[test]
fn named_union_members_are_classified_by_their_definitions() {
    let codes = |source: &str| -> Vec<&'static str> {
        let checked = desen_core::check::check_value("structure.parameters", source);
        checked.diagnostics.iter().map(|d| d.code).collect()
    };
    // `desen::Space` is a symbol union and `desen::Point` a record.
    assert_eq!(codes("{ $s: desen::Space | desen::Point }"), Vec::<&str>::new());
    assert_eq!(codes("{ $s: desen::Space | desen::Modality | text }"), Vec::<&str>::new());
    // `desen::Track` holds `length`, which is numeric like `number`.
    assert_eq!(codes("{ $s: desen::Track | number }"), vec!["D2404"]);
    assert_eq!(codes("{ $s: desen::Space | viewport }"), vec!["D2404"]);
    assert_eq!(codes("{ $s: desen::Space | symbol }"), vec!["D2404"]);
    assert_eq!(codes("{ $s: desen::Point | desen::Rect }"), vec!["D2404"]);

    // A package's own names, in a parameter and in `types.dsn`.
    let parameter = |ty: &str| format!("  structure.parameters: {{ $s: ({ty})? }}\n");
    let size = "type Size = sm | md\n";
    assert_eq!(package_codes(size, &parameter("Size | desen::Point")), Vec::<&str>::new());
    assert_eq!(package_codes(size, &parameter("Size | md")), vec!["D2404"]);
    let wide = "type Where = desen::Space | desen::Point\n\ntype Wide = desen::Track | number\n";
    assert_eq!(package_codes(wide, &parameter("Where")), vec!["D2404"]);

    // A join is a union only of kind-disjoint types (05 §5.6 items 8–9):
    // a symbol union and a record are, `desen::Track` and `angle` are not.
    let join = |a: &str, b: &str| {
        format!(
            "  structure.parameters: {{ $a: {a}, $b: {b}, $c: boolean = false }}\n  \
             state.derived: {{ $d = $c ? $a : $b }}\n"
        )
    };
    let space_or_point = join("desen::Space = viewport", "desen::Point = { x: 0, y: 0 }");
    assert_eq!(package_codes("", &space_or_point), Vec::<&str>::new());
    assert_eq!(package_codes("", &join("desen::Track = 0", "angle = 0deg")), vec!["D2403"]);
}

/// The chat sample's `bindings.json` (the `json` block of its page) passes
/// the deploy check against the sample's package (04 §13): the spec's
/// larger example of the file, with pagination, streams and uploads.
#[test]
fn the_chat_sample_bindings_pass_the_deploy_check() {
    let mut samples = sample_packages(&repo().join("docs/samples"));
    complete(&mut samples);
    let (_, files) = samples.into_iter().find(|(page, _)| page == "chat.md").unwrap();
    let (package, diagnostics) = desen_core::syntax::parse_package(&files);
    assert!(diagnostics.is_empty(), "{}", show(&diagnostics));
    let page = std::fs::read_to_string(repo().join("docs/samples/chat.md")).unwrap();
    let start = page.find("```json\n").unwrap() + "```json\n".len();
    let length = page[start..].find("```").unwrap();
    let bindings = &page[start..start + length];
    let diagnostics = desen_core::binding::deploy_check(bindings.as_bytes(), &package.unwrap());
    assert!(diagnostics.is_empty(), "{}", show(&diagnostics));
}
