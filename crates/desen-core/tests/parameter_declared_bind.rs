//! Bind arguments alias declared cells, independently of optional reads.

fn check(target_type: &str, parameter_type: &str, argument: &str) -> Vec<desen_core::diag::Diagnostic> {
    check_with_types(
        "",
        &format!("map<{{ title: {target_type} }}>"),
        &format!("bind {parameter_type}"),
        argument,
    )
}

fn check_with_types(
    types: &str,
    target_type: &str,
    parameter_type: &str,
    argument: &str,
) -> Vec<desen_core::diag::Diagnostic> {
    let initializer = if types.is_empty() { " = {}" } else { "" };
    let mut files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/declared-bind\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("pages/home.dsn".into(), format!("page home\n\nthing home\n  state.local: {{ $rows: {target_type}{initializer} }}\n\n  thing copy\n    structure.instance: bound\n    value: {argument}\n").into_bytes()),
        ("templates/bound.dsn".into(), format!("thing bound\n  structure.template: true\n  structure.parameters: {{ $value: {parameter_type} }}\n").into_bytes()),
    ];
    if !types.is_empty() {
        files.push(("types.dsn".into(), types.as_bytes().to_vec()));
    }
    desen_core::check::check_files(&files).1
}

#[test]
fn transparent_optional_aliases_preserve_cell_types() {
    for (ty, argument) in [
        ("map<text?>?", "$rows[\"a\"]"),
        ("map<text?>?", "$rows.a"),
        ("list<text?>?", "$rows[0]"),
        ("{ title: text? }?", "$rows.title"),
    ] {
        let diagnostics = check_with_types(&format!("type Rows = {ty}\n"), "Rows", "bind text?", argument);
        assert!(!diagnostics.iter().any(|d| d.is_error()), "{ty}: {argument}: {diagnostics:?}");
    }
}

#[test]
fn optional_alias_reads_remain_optional_for_value_arguments() {
    let diagnostics = check_with_types("type Rows = { title: text }?\n", "Rows", "text", "$rows.title");
    assert!(diagnostics.iter().any(|d| d.code == "D2301"), "{diagnostics:?}");
    assert!(!diagnostics.iter().any(|d| d.code == "D2505"), "{diagnostics:?}");
}

#[test]
fn optional_links_preserve_the_last_fields_declared_bind_type() {
    for argument in ["$rows[\"a\"].title", "$rows.a.title"] {
        let diagnostics = check("text", "text", argument);
        assert!(!diagnostics.iter().any(|d| d.is_error()), "{argument}: {diagnostics:?}");
    }
}

#[test]
fn optional_read_types_do_not_make_a_different_cell_type_bindable() {
    let diagnostics = check("text", "text?", "$rows[\"a\"].title");
    assert!(diagnostics.iter().any(|d| d.code == "D3002"), "{diagnostics:?}");
}

#[test]
fn declared_optional_fields_keep_their_exact_bind_type() {
    let diagnostics = check("text?", "text?", "$rows[\"a\"].title");
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let diagnostics = check("text?", "text", "$rows[\"a\"].title");
    assert!(diagnostics.iter().any(|d| d.code == "D3002"), "{diagnostics:?}");
}

#[test]
fn bind_still_requires_a_variable_root() {
    let diagnostics = check("text", "text", "\"hello\"");
    assert!(diagnostics.iter().any(|d| d.code == "D3002"), "{diagnostics:?}");
}
