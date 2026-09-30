//! Primitive asset aliases retain the same contextual bare-name resolution.

#![allow(clippy::unwrap_used, clippy::panic)]

use desen_core::check::check_package;
use desen_core::syntax::parse_package;

#[test]
fn bare_assets_resolve_through_transparent_font_image_and_vector_aliases() {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage test/asset-aliases\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("types.dsn".into(), b"type Face = font\n\ntype Picture = image\n\ntype Icon = vector\n\ntype Faces = { first: Face, second: Face? }\n".to_vec()),
        ("templates/styled.dsn".into(), b"thing styled\n  structure.template: true\n  structure.parameters: { $face: Face?, $picture: Picture?, $icon: Icon?, $faces: Faces? }\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  face: sans\n  picture: photo\n  icon: arrow\n  faces: { first: mono, second: emoji }\n  structure.instance: styled\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let diagnostics = check_package(&package.unwrap());
    assert!(
        diagnostics.iter().all(|d| !d.is_error()),
        "asset aliases must accept the same names as their definitions: {diagnostics:?}"
    );
}
