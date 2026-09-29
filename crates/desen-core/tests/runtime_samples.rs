//! The runtime on the sample packages of docs/samples: every sample that
//! forms an app either launches, and every mounted thing takes a round of
//! input events, without a panic, or uses constructs this engine build
//! does not implement and is refused with an R7403 at each use. Runtime
//! diagnostics are expected (contracts and assets are not part of this
//! runtime) and not checked.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use desen_core::compile::CompileError;
use desen_core::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
use desen_core::syntax::parse_package;
use desen_core::value::Value;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The path of a `.dsn` block: from its heading when it names one, else
/// from its first keyword and name.
fn block_path(heading: &str, first_line: &str) -> Option<String> {
    let named = heading.split(|c: char| c == '`' || c.is_whitespace()).find(|w| w.ends_with(".dsn"));
    let first_word = first_line.split_whitespace().next()?;
    match first_word {
        "desen" => return Some("package.dsn".to_string()),
        "type" | "data" | "action" => return Some(named.unwrap_or("contract.dsn").to_string()),
        _ => {}
    }
    if let Some(named) = named.filter(|n| n.contains('/')) {
        return Some(named.to_string());
    }
    let folder = match first_word {
        "variables" => "variables",
        "sample" => "samples",
        "thing" => "templates",
        "page" => "pages",
        _ => return None,
    };
    let name = first_line.split_whitespace().nth(1)?.trim_end_matches(':');
    Some(format!("{folder}/{name}.dsn"))
}

/// Each sample page's blocks as package files.
fn sample_packages() -> BTreeMap<String, Vec<(String, Vec<u8>)>> {
    let mut packages = BTreeMap::new();
    let dir = repo().join("docs/samples");
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    pages.sort();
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
            let fence = line.chars().take_while(|&c| c == '`').count();
            if fence >= 3 {
                let start = i + 1;
                let mut end = start;
                while end < lines.len() && lines[end] != &line[..fence] {
                    end += 1;
                }
                let body = &lines[start..end.min(lines.len())];
                i = end + 1;
                if !line[fence..].trim().is_empty() {
                    continue;
                }
                let first = body.iter().find(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//"));
                if let Some(first) = first.filter(|f| !f.starts_with(' '))
                    && let Some(path) = block_path(&heading, first)
                {
                    let mut text = body.join("\n");
                    text.push('\n');
                    files.push((path, text.into_bytes()));
                }
                continue;
            }
            i += 1;
        }
        if files.iter().any(|(p, _)| p == "package.dsn") {
            packages.insert(page.file_name().unwrap().to_string_lossy().to_string(), files);
        }
    }
    packages
}

const EVENTS: [&str; 6] = [
    "interaction.pointer.press",
    "interaction.pointer.release",
    "interaction.pointer.click",
    "interaction.pointer.double-click",
    "interaction.pointer.hover",
    "input.commit",
];

#[test]
fn every_sample_package_runs_or_is_refused_without_a_panic() {
    let packages = sample_packages();
    let (mut ran, mut refused) = (0, 0);
    for (page, files) in packages {
        let (package, _) = parse_package(&files);
        let Some(package) = package else { continue };
        let mut runtime = match Runtime::new(&package) {
            Ok(runtime) => runtime,
            // A library has no entry screen to launch.
            Err(CompileError::NoEntry) => continue,
            Err(CompileError::Unimplemented(uses)) => {
                assert!(uses.iter().all(|d| d.code == "R7403" && !d.file.is_empty()), "{page}: {uses:?}");
                refused += 1;
                continue;
            }
        };
        let mut host = NoHost;
        runtime.launch(
            &mut host,
            LaunchOptions {
                seed: 42,
                time: 1_000.0,
                environment: test_host::environment(),
                storage: Vec::new(),
            },
        );
        let mut time = 1_000.0;
        for info in runtime.things() {
            for path in EVENTS {
                if !runtime.is_mounted(info.thing) {
                    break;
                }
                time += 1.0;
                let event = Event::ontology(path).unwrap();
                let payload = Payload::record(Value::None);
                runtime.dispatch_event(
                    &mut host,
                    TaskKind::Input { activation: true },
                    time,
                    info.thing,
                    &event,
                    &payload,
                );
                let _ = runtime.leaf(&mut host, info.thing, desen_core::leaf!("content.text.value"));
                let _ = runtime.effective(&mut host, info.thing, desen_core::leaf!("existence.visible"));
            }
        }
        assert!(runtime.root().is_some(), "{page}: the entry screen mounted");
        ran += 1;
    }
    assert!(ran + refused >= 4, "only {ran} samples launched and {refused} were refused");
}
