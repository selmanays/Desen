//! Parameter optionality follows transparent aliases, including bind.

#[test]
fn optional_parameter_aliases_reject_defaults_without_changing_required_parameters() {
    let files = |parameters: &str| {
        vec![
            (
                "package.dsn".into(),
                b"desen 1\n\npackage test/parameter-aliases\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"
                    .to_vec(),
            ),
            (
                "types.dsn".into(),
                b"type Maybe = text?\n\ntype Again = Maybe\n\ntype Required = text\n\ntype Anything = any\n"
                    .to_vec(),
            ),
            (
                "templates/card.dsn".into(),
                format!("thing card\n  structure.template: true\n  structure.parameters: {parameters}\n")
                    .into_bytes(),
            ),
        ]
    };
    for ty in ["text?", "Maybe", "Again", "bind text?", "bind Maybe", "bind Again", "any", "Anything"] {
        let (_, diagnostics) = desen_core::check::check_files(&files(&format!("{{ $value: {ty} = \"x\" }}")));
        assert!(diagnostics.iter().any(|d| d.code == "D3010"), "{ty}: {diagnostics:?}");
    }
    for parameters in [
        "{ $value: Maybe }",
        "{ $value: Again }",
        "{ $value: bind Again }",
        "{ $value: Required }",
        "{ $value: Required = \"x\" }",
    ] {
        let (_, diagnostics) = desen_core::check::check_files(&files(parameters));
        assert!(!diagnostics.iter().any(|d| d.is_error()), "{parameters}: {diagnostics:?}");
    }
    let mut unresolved = files("{ $value: Unresolved = \"x\" }");
    unresolved[1].1.extend_from_slice(b"\ntype Unresolved = Missing\n");
    let (_, diagnostics) = desen_core::check::check_files(&unresolved);
    assert!(!diagnostics.iter().any(|d| d.code == "D3010"), "{diagnostics:?}");
    let diagnostics =
        desen_core::check::check_value("structure.parameters", "{ $value: Unknown = \"x\" }").diagnostics;
    assert!(!diagnostics.iter().any(|d| d.code == "D3010"), "{diagnostics:?}");
}
