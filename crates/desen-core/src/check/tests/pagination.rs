use super::{run, show};

const CONTRACT: &str = "data ordinary(): list<number>\ndata paged(): list<number>\n  paginated: true\n";
fn source(value: &str) -> String {
    format!(
        "page home\n\nthing home\n  structure.screen: true\n  data.binding: {{ $ordinary = ordinary(), $paged = paged() }}\n  data.pagination.source: {value}\n"
    )
}

#[test]
fn pagination_source_rejects_non_paginated_binding_with_the_same_result_type() {
    let bad = run(&[("pages/home.dsn", &source("$ordinary")), ("contract.dsn", CONTRACT)]);
    assert!(bad.iter().any(|d| d.code == "D3501"), "{}", show(&bad));
    let good = run(&[("pages/home.dsn", &source("$paged")), ("contract.dsn", CONTRACT)]);
    assert!(!good.iter().any(|d| d.code == "D3501"), "{}", show(&good));
}

#[test]
fn pagination_source_rejects_a_computed_choice_between_paginated_sources() {
    let bad = run(&[("pages/home.dsn", &source("true ? $paged : $paged")), ("contract.dsn", CONTRACT)]);
    assert!(bad.iter().any(|d| d.code == "D3501"), "{}", show(&bad));
    let good = run(&[("pages/home.dsn", &source("$paged")), ("contract.dsn", CONTRACT)]);
    assert!(!good.iter().any(|d| d.code == "D3501"), "{}", show(&good));
}

#[test]
fn pagination_source_rejects_a_derived_alias_of_a_paginated_source() {
    let bad = source("$copied").replace(
        "  data.pagination.source:",
        "  state.derived: { $copied = $paged }\n  data.pagination.source:",
    );
    let out = run(&[("pages/home.dsn", &bad), ("contract.dsn", CONTRACT)]);
    assert!(out.iter().any(|d| d.code == "D3501"), "{}", show(&out));
    let good = run(&[("pages/home.dsn", &source("$paged")), ("contract.dsn", CONTRACT)]);
    assert!(!good.iter().any(|d| d.code == "D3501"), "{}", show(&good));
}

fn cached(files: &[(&str, &str)]) -> Vec<crate::diag::Diagnostic> {
    let mut files: Vec<(String, Vec<u8>)> =
        files.iter().map(|(path, text)| ((*path).to_string(), text.as_bytes().to_vec())).collect();
    files.push(("package.dsn".into(), super::MANIFEST.as_bytes().to_vec()));
    let (package, diagnostics) = crate::syntax::parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    crate::check::checked(&package.unwrap()).0.to_vec()
}

const INNER: &str = "thing inner\n  data.pagination.source: $chosen\n  structure.template: true\n  structure.parameters: { $chosen: source<list<number>> }\n";
fn host(argument: &str) -> String {
    format!(
        "page home\n\nthing home\n  structure.screen: true\n  data.binding: {{ $ordinary = ordinary(), $paged = paged() }}\n  thing list\n    chosen: {argument}\n    structure.instance: inner\n"
    )
}

#[test]
fn pagination_parameter_checks_each_actual_instance_argument() {
    let bad = run(&[
        ("pages/home.dsn", &host("$ordinary")),
        ("templates/inner.dsn", INNER),
        ("contract.dsn", CONTRACT),
    ]);
    assert!(bad.iter().any(|d| d.code == "D3501" && d.file == "pages/home.dsn"), "{}", show(&bad));
    let good = run(&[
        ("pages/home.dsn", &host("$paged")),
        ("templates/inner.dsn", INNER),
        ("contract.dsn", CONTRACT),
    ]);
    assert!(!good.iter().any(|d| d.code == "D3501"), "{}", show(&good));
}

#[test]
fn pagination_requirement_follows_nested_parameters_after_a_warm_checker_read() {
    let outer = "thing outer\n  structure.template: true\n  structure.parameters: { $passed: source<list<number>> }\n  thing nested\n    chosen: $passed\n    structure.instance: inner\n";
    let home = host("$ordinary")
        .replace("chosen: $ordinary", "passed: $ordinary")
        .replace("structure.instance: inner", "structure.instance: outer");
    let unused = INNER.replace("  data.pagination.source: $chosen\n", "");
    let first = cached(&[
        ("pages/home.dsn", &home),
        ("templates/outer.dsn", outer),
        ("templates/inner.dsn", &unused),
        ("contract.dsn", CONTRACT),
    ]);
    assert!(!first.iter().any(|d| d.code == "D3501"), "{}", show(&first));
    let second = cached(&[
        ("pages/home.dsn", &home),
        ("templates/outer.dsn", outer),
        ("templates/inner.dsn", INNER),
        ("contract.dsn", CONTRACT),
    ]);
    assert!(second.iter().any(|d| d.code == "D3501" && d.file == "pages/home.dsn"), "{}", show(&second));
    let good_home = home.replace("passed: $ordinary", "passed: $paged");
    let good = cached(&[
        ("pages/home.dsn", &good_home),
        ("templates/outer.dsn", outer),
        ("templates/inner.dsn", INNER),
        ("contract.dsn", CONTRACT),
    ]);
    assert!(!good.iter().any(|d| d.code == "D3501"), "{}", show(&good));
}
