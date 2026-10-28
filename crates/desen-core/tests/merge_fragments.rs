//! Existing public native spans must distinguish actual inline identities.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use desen_core::syntax::{self, document::File};

#[test]
fn type_key_has_its_own_native_fragment_instead_of_its_type_name_or_body() {
    let (file, diagnostics) = syntax::parse_file("types.dsn", b"type Row key id\n  id: number\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let file = file.unwrap();
    let File::Types(types) = &file else { panic!("not types") };
    let addr = syntax::span_addr(&types.types[0]);
    let (text, spans) = syntax::format_file_spans(&file).unwrap();
    assert!(
        spans.iter().any(|span| span.addr == addr && text.get(span.start..span.end) == Some("id")),
        "{text}: {spans:?}"
    );
}

#[test]
fn placement_fragment_contains_its_real_key_and_value() {
    let source = b"page home\n  placements: { home: { x: 1, y: 2 } }\n\nthing home\n";
    let (file, diagnostics) = syntax::parse_file("pages/home.dsn", source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let file = file.unwrap();
    let File::Page(page) = &file else { panic!("not a page") };
    let addr = syntax::span_addr(page.placements.get("home").unwrap());
    let (text, spans) = syntax::format_file_spans(&file).unwrap();
    assert!(
        spans
            .iter()
            .any(|span| span.addr == addr && text.get(span.start..span.end) == Some("home: { x: 1, y: 2 }")),
        "{text}: {spans:?}"
    );
}
