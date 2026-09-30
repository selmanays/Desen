//! Match coverage and literal compatibility resolve optional aliases.

#![allow(clippy::unwrap_used, clippy::expect_used)]

fn diagnostics(value: &str) -> Vec<desen_core::diag::Diagnostic> {
    let body = format!(
        "page home\n\nthing home\n  state.local: {{ $maybe: MaybeFlag = true, $flag: Flag = true }}\n  existence.visible: {value}\n"
    );
    let files = [
        (
            "package.dsn".into(),
            b"desen 1\n\npackage test/match-alias\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        ("types.dsn".into(), b"type Flag = boolean\ntype MaybeFlag = Flag?\n".to_vec()),
        ("pages/home.dsn".into(), body.into_bytes()),
    ];
    let (package, parse) = desen_core::syntax::parse_package(&files);
    assert!(parse.is_empty(), "{parse:?}");
    desen_core::check::check_package(&package.unwrap())
}

#[test]
fn none_pattern_is_compatible_with_an_optional_alias() {
    let result = diagnostics("match $maybe { none: true, true: false, false: true }");
    assert!(!result.iter().any(|d| d.is_error()), "{result:?}");
    let result = diagnostics("match $flag { none: true, _: false }");
    assert!(result.iter().any(|d| d.code == "D2307"), "nonoptional booleans still reject none: {result:?}");
}

#[test]
fn exhaustive_alias_patterns_must_cover_none() {
    let result = diagnostics("match $flag { true: true, false: false }");
    assert!(!result.iter().any(|d| d.is_error()), "both boolean values are covered: {result:?}");
    let result = diagnostics("match $maybe { true: true, false: false }");
    assert!(result.iter().any(|d| d.code == "D2302"), "none is an uncovered value: {result:?}");
    let result = diagnostics("match $maybe { true: true, false: false, _: true }");
    assert!(!result.iter().any(|d| d.is_error()), "{result:?}");
}

#[test]
fn tuple_alias_coverage_includes_the_none_combinations() {
    let result =
        diagnostics("match ($maybe, $flag) { (none, _): false, (true, _): true, (false, _): false }");
    assert!(!result.iter().any(|d| d.is_error()), "{result:?}");
    let result = diagnostics("match ($maybe, $flag) { (true, _): true, (false, _): false }");
    assert!(result.iter().any(|d| d.code == "D2302"), "{result:?}");
}
