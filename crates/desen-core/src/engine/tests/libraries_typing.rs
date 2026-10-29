//! Dependency interfaces use the actual native source/type context.
use crate::check::check_files;

fn diagnostics(
    argument: &str,
    parameters: &str,
    types: Option<&str>,
    host_types: Option<&str>,
) -> Vec<crate::diag::Diagnostic> {
    let app = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n  uses\n    ui: \"acme/ui@0.1.0\"\n";
    let page = format!(
        "page app\n\nthing app\n  state.local: {{ $count: number = 0 }}\n  structure.screen: true\n\n  thing item\n{argument}    structure.instance: ui::card\n"
    );
    let library = "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n";
    let template = format!("thing card\n  structure.template: true\n  structure.parameters: {parameters}\n");
    let mut files = vec![
        ("package.dsn", app),
        ("pages/app.dsn", &page),
        ("packages/ui/package.dsn", library),
        ("packages/ui/templates/card.dsn", &template),
    ];
    if let Some(types) = types {
        files.push(("packages/ui/types.dsn", types));
    }
    if let Some(types) = host_types {
        files.push(("types.dsn", types));
    }
    check_files(
        &files
            .into_iter()
            .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
            .collect::<Vec<_>>(),
    )
    .1
}

#[test]
fn a_foreign_template_requires_its_declared_argument() {
    let diagnostics = diagnostics("", "{ $label: text }", None, None);
    assert!(diagnostics.iter().any(|d| d.code == "D3001" && d.file == "pages/app.dsn"), "{diagnostics:#?}");
}

#[test]
fn a_foreign_template_rejects_an_unknown_argument() {
    let diagnostics = diagnostics("    missing: 1\n", "{ $label: text = \"default\" }", None, None);
    assert!(diagnostics.iter().any(|d| d.code == "D3009" && d.file == "pages/app.dsn"), "{diagnostics:#?}");
}

#[test]
fn a_foreign_template_argument_uses_its_source_named_type() {
    let diagnostics = diagnostics(
        "    value: { label: 42 }\n",
        "{ $value: Payload }",
        Some("type Payload\n  label: text\n"),
        Some("type Payload\n  label: number\n"),
    );
    assert!(diagnostics.iter().any(|d| d.code == "D2406" && d.file == "pages/app.dsn"), "{diagnostics:#?}");
}

#[test]
fn foreign_bind_arguments_share_the_native_overlap_rule() {
    let diagnostics = diagnostics(
        "    first: $count\n    second: $count\n",
        "{ $first: bind number, $second: bind number }",
        None,
        None,
    );
    assert!(diagnostics.iter().any(|d| d.code == "D1103" && d.file == "pages/app.dsn"), "{diagnostics:#?}");
}

#[test]
fn a_foreign_parameter_cannot_capture_the_host_alias() {
    let diagnostics = diagnostics(
        "    value: { label: 42 }\n",
        "{ $value: ui::Payload }",
        Some("type Payload\n  label: text\n"),
        Some("type Local = ui::Payload\n"),
    );
    // A library cannot name its host's `ui` alias: the actual native source
    // checker reports that; it must not be treated as host-local any.
    assert!(
        diagnostics.iter().any(|d| d.code == "D1106" && d.file == "packages/ui/templates/card.dsn"),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_host_alias_of_a_foreign_type_requires_the_actual_fields() {
    let files = [
        (
            "package.dsn",
            "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n  uses\n    ui: \"acme/ui@0.1.0\"\n",
        ),
        ("types.dsn", "type Local = ui::Payload\n"),
        (
            "pages/app.dsn",
            "page app\n\nthing app\n  state.local: { $value: Local = { label: 42 } }\n  structure.screen: true\n",
        ),
        ("packages/ui/package.dsn", "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n"),
        ("packages/ui/types.dsn", "type Payload\n  label: text\n"),
    ];
    let diagnostics = check_files(
        &files
            .into_iter()
            .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
            .collect::<Vec<_>>(),
    )
    .1;
    assert!(diagnostics.iter().any(|d| d.code == "D2406" && d.file == "pages/app.dsn"), "{diagnostics:#?}");
}

#[test]
fn the_native_file_checker_reports_a_missing_dependency_folder() {
    let files = [
        (
            "package.dsn",
            "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n  uses\n    ui: \"acme/ui@0.1.0\"\n",
        ),
        ("pages/app.dsn", "page app\n\nthing app\n  structure.screen: true\n"),
    ];
    let diagnostics = check_files(
        &files
            .into_iter()
            .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
            .collect::<Vec<_>>(),
    )
    .1;
    assert!(diagnostics.iter().any(|d| d.code == "D6111"), "{diagnostics:#?}");
}
