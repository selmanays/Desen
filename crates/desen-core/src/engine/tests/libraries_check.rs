//! File checking and runtime loading use one source-local selector.

use crate::check::check_files;

fn check(files: &[(&str, &str)]) -> Vec<crate::diag::Diagnostic> {
    let files =
        files.iter().map(|(path, text)| (path.to_string(), text.as_bytes().to_vec())).collect::<Vec<_>>();
    check_files(&files).1
}

const HOST: &str = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
const LIBRARY: &str = "desen 1\n\npackage acme/widget\n  version: \"0.1.0\"\n  engine: \"1.0\"\n";

#[test]
fn file_check_resolves_the_actual_embedded_entry() {
    let diagnostics = check(&[
        ("package.dsn", HOST),
        (
            "pages/app.dsn",
            "page app\n\nthing app\n  structure.screen: true\n\n  thing preview\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"missing\"\n",
        ),
        ("embedded/acme/widget@0.1.0/package.dsn", LIBRARY),
    ]);
    assert!(diagnostics.iter().any(|d| d.code == "D3405" && d.file == "pages/app.dsn"), "{diagnostics:#?}");
}

#[test]
fn file_check_checks_embedded_entries_inside_dependencies() {
    let host = format!("{HOST}  uses\n    ui: \"acme/ui@0.1.0\"\n");
    let ui = "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n";
    let diagnostics = check(&[
        ("package.dsn", &host),
        ("pages/app.dsn", "page app\n\nthing app\n  structure.screen: true\n"),
        ("packages/ui/package.dsn", ui),
        (
            "packages/ui/templates/preview.dsn",
            "thing preview\n  structure.template: true\n  structure.package.source: \"acme/widget@0.1.0\"\n  structure.package.entry: \"app\"\n",
        ),
        ("packages/ui/embedded/acme/widget@0.1.0/package.dsn", LIBRARY),
    ]);
    assert!(
        diagnostics.iter().any(|d| d.code == "D3405" && d.file == "packages/ui/templates/preview.dsn"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics.iter().filter(|d| d.code == "D3405").all(|d| d
            .identity
            .as_deref()
            .is_some_and(|id| id.starts_with("packages/ui/templates/preview.dsn#"))),
        "{diagnostics:#?}"
    );
}

#[test]
fn file_check_checks_nested_embedded_container_ownership() {
    let outer = "desen 1\n\npackage acme/outer\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: outer\n";
    let diagnostics = check(&[
        ("package.dsn", HOST),
        (
            "pages/app.dsn",
            "page app\n\nthing app\n  structure.screen: true\n\n  thing preview\n    structure.package.source: \"acme/outer@0.1.0\"\n",
        ),
        ("embedded/acme/outer@0.1.0/package.dsn", outer),
        (
            "embedded/acme/outer@0.1.0/pages/outer.dsn",
            "page outer\n\nthing outer\n  structure.screen: true\n\n  thing nested\n    content.text.value: \"conflict\"\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"card\"\n",
        ),
        ("embedded/acme/outer@0.1.0/embedded/acme/widget@0.1.0/package.dsn", LIBRARY),
        (
            "embedded/acme/outer@0.1.0/embedded/acme/widget@0.1.0/templates/card.dsn",
            "thing card\n  structure.template: true\n",
        ),
    ]);
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == "D3406" && d.file == "embedded/acme/outer@0.1.0/pages/outer.dsn"),
        "{diagnostics:#?}"
    );
}
