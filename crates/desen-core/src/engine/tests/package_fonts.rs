//! Candidate `engine/tests/package_fonts.rs`; uses pre-existing public
//! Load/Launch/Tick/Frame/Font APIs. Not compiled or executed.

use super::*;
use crate::base::archive::{Archive, Entry};
use crate::text::{Face, Font};
use desen_frame::{Command, Resource};
use std::sync::Arc;

const MANIFEST: &str =
    "desen 1\n\npackage test/fonts\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";

fn load(files: Vec<(&str, Vec<u8>)>) -> (Engine, desen_frame::LoadResult) {
    let entries = files.into_iter().map(|(path, bytes)| Entry { path: path.to_string(), bytes }).collect();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("the real load result")
    };
    (engine, result)
}

fn outline(bytes: &[u8], oblique: bool) -> Vec<Command> {
    let face = Face::new(Font::from_shared(Arc::from(bytes)).unwrap(), &[]).unwrap();
    let face = if oblique { face.with_synthetic_oblique() } else { face };
    face.outline(face.glyph_index('M').unwrap()).unwrap()
}

fn assert_drawn(out: &TickOutput, wanted: &[Command]) {
    let frame = out.frame.as_ref().expect("a real frame");
    assert!(
        frame.resources.add.iter().any(|resource| matches!(resource,
            Resource::Glyph(glyph) if glyph.commands == wanted)),
        "the authored font's actual outline must reach the frame, not the sans fallback"
    );
    assert!(
        frame_parts(out).iter().any(|part| matches!(part,
        PartKind::Text(text) if !text.glyphs.is_empty())),
        "the outline is actually referenced by text"
    );
}

#[test]
fn package_font_actual_bytes_shape_and_emit_the_authored_glyph() {
    let bytes = crate::text::bundled::MONO_REGULAR_BYTES;
    let page = b"page app\n\nthing app\n  structure.screen: true\n  content.text.value: \"M\"\n  content.text.font: editorial\n  content.text.size: 30\n";
    let (mut engine, result) = load(vec![
        ("package.dsn", MANIFEST.as_bytes().to_vec()),
        ("pages/app.dsn", page.to_vec()),
        ("assets/fonts/editorial/400.ttf", bytes.to_vec()),
    ]);
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 300.0, 100.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_drawn(&out, &outline(bytes, false));
}

#[test]
fn dependency_font_reaches_the_frame_through_its_real_qualified_asset() {
    let manifest = format!("{MANIFEST}  uses\n    ui: \"test/library@0.1.0\"\n");
    let page = b"page app\n\nthing app\n  structure.screen: true\n  content.text.value: \"M\"\n  content.text.font: ui::editorial\n";
    let bytes = crate::text::bundled::MONO_REGULAR_BYTES;
    let (mut engine, result) = load(vec![
        ("package.dsn", manifest.into_bytes()),
        ("pages/app.dsn", page.to_vec()),
        (
            "packages/ui/package.dsn",
            b"desen 1\n\npackage test/library\n  version: \"0.1.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        ("packages/ui/assets/fonts/editorial/400.ttf", bytes.to_vec()),
    ]);
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 300.0, 100.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_drawn(&out, &outline(bytes, false));
}

#[test]
fn a_package_font_in_a_rich_run_uses_the_same_actual_glyph_pipeline() {
    let bytes = crate::text::bundled::MONO_REGULAR_BYTES;
    let page = b"page app\n\nthing app\n  structure.screen: true\n  content.text.value: \"M\"\n  content.text.runs: [{ start: 0, end: 1, font: editorial }]\n";
    let (mut engine, result) = load(vec![
        ("package.dsn", MANIFEST.as_bytes().to_vec()),
        ("pages/app.dsn", page.to_vec()),
        ("assets/fonts/editorial/400.ttf", bytes.to_vec()),
    ]);
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 300.0, 100.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_drawn(&out, &outline(bytes, false));
}

#[test]
fn an_upright_only_package_face_uses_the_normative_synthetic_oblique() {
    let bytes = crate::text::bundled::MONO_REGULAR_BYTES;
    let page = b"page app\n\nthing app\n  structure.screen: true\n  content.text.value: \"M\"\n  content.text.font: editorial\n  content.text.italic: true\n";
    let (mut engine, result) = load(vec![
        ("package.dsn", MANIFEST.as_bytes().to_vec()),
        ("pages/app.dsn", page.to_vec()),
        ("assets/fonts/editorial/400.ttf", bytes.to_vec()),
    ]);
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 300.0, 100.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_drawn(&out, &outline(bytes, true));
}

#[test]
fn malformed_package_font_bytes_are_rejected_instead_of_rendering_sans() {
    let (mut engine, result) = load(vec![
        ("package.dsn", MANIFEST.as_bytes().to_vec()),
        ("pages/app.dsn", b"page app\n\nthing app\n  structure.screen: true\n  content.text.value: \"M\"\n  content.text.font: editorial\n".to_vec()),
        ("assets/fonts/editorial/400.ttf", b"not a font".to_vec()),
    ]);
    assert!(!result.ok, "invalid package font bytes cannot load successfully");
    assert!(result.diagnostics.iter().any(|d| d.code == "D6305"), "{:?}", result.diagnostics);
    engine.send(launch(2.0, 300.0, 100.0));
    let after = tick(&mut engine, 3.0);
    assert!(
        !frame_parts(&after).iter().any(|part| matches!(part, PartKind::Text(_))),
        "a rejected font must not silently paint fallback text"
    );
}

#[test]
fn a_package_variable_font_is_rejected_while_the_engine_font_remains_unchanged() {
    let (mut engine, result) = load(vec![
        ("package.dsn", MANIFEST.as_bytes().to_vec()),
        ("pages/app.dsn", b"page app\n\nthing app\n  structure.screen: true\n  content.text.value: \"M\"\n  content.text.font: editorial\n".to_vec()),
        ("assets/fonts/editorial/400.ttf", crate::text::bundled::SANS_UPRIGHT_BYTES.to_vec()),
    ]);
    assert!(!result.ok, "a package cannot select the bundled parser's variable-font privilege");
    assert!(result.diagnostics.iter().any(|d| d.code == "D6305"), "{:?}", result.diagnostics);
    engine.send(launch(2.0, 300.0, 100.0));
    let after = tick(&mut engine, 3.0);
    assert!(!frame_parts(&after).iter().any(|part| matches!(part, PartKind::Text(_))));
}
