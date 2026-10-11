//! Round-trip over every canonical text in the repository: the playground
//! package and the complete `.dsn` blocks of docs/samples (08 §5.3).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use desen_core::syntax::document::File;
use desen_core::syntax::{format_file, parse_file, parse_package};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Asserts fmt(t) == t and parse(fmt(t)) == parse(t); returns the problem.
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
    let root = repo().join("app/project/desen.package");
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
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let package = package.unwrap();
    assert_eq!(package.manifest.owner, "desen");
    assert_eq!(package.pages.len(), 4);
    assert_eq!(package.templates.len(), 17);
    assert_eq!(package.screens().count(), 4);
    assert_eq!(package.templates().count(), 17);
    let printed = desen_core::syntax::format_package(&package);
    assert_eq!(printed.len(), files.len());
    for ((path, text), (source_path, source)) in printed.iter().zip(&files) {
        assert_eq!(path, source_path);
        assert_eq!(text.as_bytes(), source.as_slice(), "{path}");
    }
}

/// A complete `.dsn` block of a sample page, with the file it names.
struct Block {
    page: String,
    line: usize,
    path: String,
    text: String,
}

/// The file kind of a block from its first keyword, with the file name the
/// preceding heading gives.
fn block_path(heading: &str, first_word: &str, first_line: &str) -> Option<String> {
    let named = heading
        .split(|c: char| c == '`' || c.is_whitespace())
        .find(|w| w.ends_with(".dsn"))
        .map(|w| w.to_string());
    let expected_folder = match first_word {
        "desen" => return Some("package.dsn".to_string()),
        "type" | "data" | "action" => return Some(named.unwrap_or_else(|| "contract.dsn".to_string())),
        "variables" => "variables",
        "sample" => "samples",
        "page" => "pages",
        "thing" => "templates",
        _ => return None,
    };
    if let Some(named) = named
        && named.contains('/')
    {
        return Some(named);
    }
    let name = first_line.split_whitespace().nth(1)?.trim_end_matches(':');
    Some(format!("{expected_folder}/{name}.dsn"))
}

fn sample_blocks(dir: &Path) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut pages: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    pages.sort();
    for page in pages {
        let content = std::fs::read_to_string(&page).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        let mut i = 0;
        let mut heading = String::new();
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
                let first_word = first.split_whitespace().next().unwrap_or("");
                if first.starts_with(' ') {
                    continue;
                }
                if let Some(path) = block_path(&heading, first_word, first) {
                    let mut text = body.join("\n");
                    text.push('\n');
                    blocks.push(Block {
                        page: page.file_name().unwrap().to_string_lossy().to_string(),
                        line: start,
                        path,
                        text,
                    });
                }
                continue;
            }
            i += 1;
        }
    }
    blocks
}

#[test]
fn sample_blocks_are_canonical() {
    let blocks = sample_blocks(&repo().join("docs/samples"));
    assert!(blocks.len() >= 40, "found {} blocks", blocks.len());
    let failures: Vec<String> = blocks
        .iter()
        .filter_map(|b| {
            check_canonical(&b.path, &b.text).err().map(|e| format!("{}:{}: {e}", b.page, b.line))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} blocks fail:\n{}",
        failures.len(),
        blocks.len(),
        failures.join("\n\n")
    );
}

/// A list-form `structure.example` (03 §6) breaks one example per line and
/// keeps its fields in the order written; the text checks clean.
#[test]
fn a_list_example_prints_canonically() {
    let template = "thing tool-button
  content.text.value: $label
  state.local: { $text = \"\" }
  structure.template: true
  structure.parameters: { $active: boolean = false, $label: text }
  structure.example: [
    { name: inactive, arguments: { label: \"Select\" } },
    { name: active, arguments: { active: true, label: \"Select\" } },
    {
      name: hovered,
      arguments: { label: \"Select\" },
      states: { \"tool-button@state.local:$text\": \"x\" },
      forced: { tool-button: { interaction.pointer.hovered: true } },
    },
  ]
";
    check_canonical("templates/tool-button.dsn", template).unwrap();
    let files = [
        (
            "package.dsn",
            "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
        ),
        ("screens/home.dsn", "thing home\n"),
        ("templates/tool-button.dsn", template),
    ];
    let files: Vec<(String, Vec<u8>)> =
        files.iter().map(|(p, t)| (p.to_string(), t.as_bytes().to_vec())).collect();
    let diagnostics = desen_core::check::check_files(&files).1;
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}
