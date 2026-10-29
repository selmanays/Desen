//! Embedded entry and ownership checks use the actual source package.

use super::*;
use crate::base::archive::{Archive, Entry};

const HOST: &str = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
const LIBRARY: &str = "desen 1\n\npackage acme/widget\n  version: \"0.1.0\"\n  engine: \"1.0\"\n";

fn load_source(host: &str, source: &str, extra: &[(&str, &str)]) -> desen_frame::LoadResult {
    let mut files = vec![
        ("package.dsn", HOST),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", source),
    ];
    files.extend_from_slice(extra);
    let entries = files
        .iter()
        .map(|(path, text)| Entry { path: path.to_string(), bytes: text.as_bytes().to_vec() })
        .collect();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load result")
    };
    result
}

fn has(result: &desen_frame::LoadResult, code: &str) {
    assert!(!result.ok, "the invalid embedded source was accepted");
    assert!(result.diagnostics.iter().any(|d| d.code == code), "{:#?}", result.diagnostics);
}

#[test]
fn embedded_library_requires_a_template_entry() {
    let result = load_source(
        "page app\n\nthing app\n  structure.screen: true\n\n  thing preview\n    structure.package.source: \"acme/widget@0.1.0\"\n",
        LIBRARY,
        &[("embedded/acme/widget@0.1.0/templates/card.dsn", "thing card\n  structure.template: true\n")],
    );
    has(&result, "D3405");
}

#[test]
fn embedded_entry_cannot_name_an_ordinary_source_root() {
    let result = load_source(
        "page app\n\nthing app\n  structure.screen: true\n\n  thing preview\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"plain\"\n",
        LIBRARY,
        &[("embedded/acme/widget@0.1.0/pages/work.dsn", "page work\n\nthing plain\n")],
    );
    has(&result, "D3405");
}

#[test]
fn embedded_entry_does_not_capture_a_host_screen_name() {
    let result = load_source(
        "page app\n\nthing app\n  structure.screen: true\n\n  thing preview\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"app\"\n",
        LIBRARY,
        &[],
    );
    has(&result, "D3405");
}

#[test]
fn embedded_entry_does_not_cross_into_a_dependency_namespace() {
    let result = load_source(
        "page app\n\nthing app\n  structure.screen: true\n\n  thing preview\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"ui::card\"\n",
        LIBRARY,
        &[],
    );
    has(&result, "D3405");
}

#[test]
fn embedded_source_cannot_share_its_container_with_content() {
    let source = "desen 1\n\npackage acme/widget\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: inner\n";
    let result = load_source(
        "page app\n\nthing app\n  structure.screen: true\n\n  thing preview\n    content.text.value: \"host content\"\n    structure.package.source: \"acme/widget@0.1.0\"\n",
        source,
        &[(
            "embedded/acme/widget@0.1.0/pages/inner.dsn",
            "page inner\n\nthing inner\n  structure.screen: true\n",
        )],
    );
    has(&result, "D3406");
}

#[test]
fn embedded_source_cannot_share_its_container_with_children() {
    let source = "desen 1\n\npackage acme/widget\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: inner\n";
    let result = load_source(
        "page app\n\nthing app\n  structure.screen: true\n\n  thing preview\n    structure.package.source: \"acme/widget@0.1.0\"\n\n    thing child\n",
        source,
        &[(
            "embedded/acme/widget@0.1.0/pages/inner.dsn",
            "page inner\n\nthing inner\n  structure.screen: true\n",
        )],
    );
    has(&result, "D3406");
}
