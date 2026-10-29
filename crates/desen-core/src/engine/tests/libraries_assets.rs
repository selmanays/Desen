//! Full native folder checking sees actual source asset namespaces.
use crate::check::check_files;

fn checked(body: &str, library: bool, host_vector: bool) -> Vec<crate::diag::Diagnostic> {
    let uses = if library { "  uses\n    ui: \"acme/ui@0.1.0\"\n" } else { "" };
    let manifest = format!(
        "desen 1\n\npackage test/assets\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n{uses}"
    );
    let page = format!("page home\n\nthing home\n  structure.screen: true\n{body}");
    let mut files = vec![("package.dsn", manifest.as_str()), ("pages/home.dsn", page.as_str())];
    if library {
        files.push((
            "packages/ui/package.dsn",
            "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n",
        ));
    }
    if host_vector {
        files.push(("assets/vectors/dot.svg","<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"><circle cx=\"0.5\" cy=\"0.5\" r=\"0.5\"/></svg>"));
    }
    check_files(&files.into_iter().map(|(p, t)| (p.to_string(), t.as_bytes().to_vec())).collect::<Vec<_>>()).1
}
#[test]
fn a_full_folder_rejects_a_missing_local_vector() {
    let diagnostics = checked("  content.vector: missing\n", false, false);
    assert!(diagnostics.iter().any(|d| d.code == "D1107"), "{diagnostics:#?}");
}
#[test]
fn a_qualified_asset_never_captures_the_host_asset() {
    let diagnostics = checked("  content.vector: ui::dot\n", true, true);
    assert!(diagnostics.iter().any(|d| d.code == "D1107"), "{diagnostics:#?}");
}
#[test]
fn actual_symbol_and_asset_candidates_are_reported_as_ambiguous() {
    let diagnostics = checked("  state.local: { $value: (dot | vector) = dot }\n", false, true);
    assert!(diagnostics.iter().any(|d| d.code == "D1004"), "{diagnostics:#?}");
}

#[test]
fn native_package_fonts_cannot_shadow_engine_families() {
    let files = vec![
        (
            "package.dsn".to_string(),
            b"desen 1\n\npackage test/font-source\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n"
                .to_vec(),
        ),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n  structure.screen: true\n  content.text.font: sans\n".to_vec(),
        ),
        ("assets/fonts/sans/400.ttf".to_string(), crate::text::bundled::MONO_REGULAR_BYTES.to_vec()),
    ];
    let diagnostics = check_files(&files).1;
    assert!(diagnostics.iter().any(|d| d.code == "D6003"), "{diagnostics:#?}");
}
