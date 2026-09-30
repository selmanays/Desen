//! Optional parameter aliases keep their omission behavior at call sites.

fn check(ty: &str, target: &str) -> Vec<desen_core::diag::Diagnostic> {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/parameter-callers\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
        ("types.dsn".into(), b"type Maybe = text?\n\ntype Again = Maybe\n\ntype Required = text\n".to_vec()),
        ("pages/work.dsn".into(), if target == "entry" {
            format!("page work\n\nthing home\n  structure.screen: true\n  structure.parameters: {{ $value: {ty} }}\n")
        } else if target == "navigate" {
            format!("page work\n\nthing home\n  structure.screen: true\n  interaction.pointer.click: navigate detail\n\nthing detail\n  structure.screen: true\n  structure.parameters: {{ $value: {ty} }}\n")
        } else {
            "page work\n\nthing home\n  structure.screen: true\n\n  thing copy\n    structure.instance: card\n".into()
        }.into_bytes()),
        ("templates/card.dsn".into(), format!("thing card\n  structure.template: true\n  structure.parameters: {{ $value: {ty} }}\n").into_bytes()),
    ];
    desen_core::check::check_files(&files).1
}

#[test]
fn entry_screen_omits_parameters_with_optional_aliases() {
    for ty in ["text?", "Maybe", "Again"] {
        let diagnostics = check(ty, "entry");
        assert!(!diagnostics.iter().any(|d| d.is_error()), "{ty}: {diagnostics:?}");
    }
    let diagnostics = check("Required", "entry");
    assert!(diagnostics.iter().any(|d| d.code == "D6106"), "{diagnostics:?}");
}

#[test]
fn instances_omit_parameters_with_optional_aliases() {
    for ty in ["text?", "Maybe", "Again"] {
        let diagnostics = check(ty, "instance");
        assert!(!diagnostics.iter().any(|d| d.is_error()), "{ty}: {diagnostics:?}");
    }
    let diagnostics = check("Required", "instance");
    assert!(diagnostics.iter().any(|d| d.code == "D3001"), "{diagnostics:?}");
}

#[test]
fn navigation_omits_parameters_with_optional_aliases() {
    for ty in ["text?", "Maybe", "Again"] {
        let diagnostics = check(ty, "navigate");
        assert!(!diagnostics.iter().any(|d| d.is_error()), "{ty}: {diagnostics:?}");
    }
    let diagnostics = check("Required", "navigate");
    assert!(diagnostics.iter().any(|d| d.code == "D3001"), "{diagnostics:?}");
}

#[test]
fn examples_do_not_require_values_for_optional_parameter_aliases() {
    for ty in ["text?", "Maybe", "Again"] {
        let diagnostics = check(ty, "instance");
        assert!(!diagnostics.iter().any(|d| d.code == "D3804"), "{ty}: {diagnostics:?}");
    }
    let diagnostics = check("Required", "instance");
    assert!(diagnostics.iter().any(|d| d.code == "D3804"), "{diagnostics:?}");
}
