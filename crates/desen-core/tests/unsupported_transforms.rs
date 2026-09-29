//! Unsupported authored transforms are explicit at load and projection.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::rc::Rc;

#[path = "support/environment.rs"]
mod test_host;

use desen_core::check::check_package;
use desen_core::compile::{CompileError, Program};
use desen_core::engine::running::Running;
use desen_core::engine::{Engine, Reply};
use desen_core::syntax::document::{Content, Package};
use desen_frame::{Launch, Layer, Message, MessageBody, Paint, PartKind, Rgba8, TickOutput};

fn parsed_package(body: &str) -> Package {
    let folder = desen_core::syntax::read_folder(
        vec![
            (
                "package.dsn".into(),
                Content::Text(Rc::from(
                    "desen 1\n\npackage test/transforms\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
                )),
            ),
            (
                "pages/home.dsn".into(),
                Content::Text(Rc::from(format!("page home\n\nthing home\n  structure.screen: true\n{body}"))),
            ),
        ],
        &[],
    );
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    folder.package
}

fn package(body: &str) -> Package {
    let package = parsed_package(body);
    let diagnostics = check_package(&package);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    package
}

#[test]
fn canonical_transform_keys_are_refused_but_document_data_remains_editable() {
    for (key, value) in [
        ("geometry.transform.translate.x", "20"),
        ("geometry.transform.translate.y", "20"),
        ("geometry.transform.rotate.x", "45deg"),
        ("geometry.transform.rotate.y", "45deg"),
        ("geometry.transform.rotate.z", "45deg"),
        ("geometry.transform.scale.x", "2"),
        ("geometry.transform.scale.y", "2"),
        ("geometry.transform.skew.x", "15deg"),
        ("geometry.transform.skew.y", "15deg"),
        ("geometry.transform.origin.x", "50%"),
        ("geometry.transform.origin.y", "50%"),
        ("geometry.transform.perspective", "400"),
        ("geometry.transform.rotate", "45deg"),
        ("geometry.transform.scale", "2"),
        ("geometry.transform.origin", "50%"),
        ("geometry.transform.scale.x", "none"),
        ("geometry.transform.scale", "none"),
    ] {
        let body = format!("  {key}: {value}\n");
        let package = if value == "none" {
            let package = parsed_package(&body);
            assert!(check_package(&package).iter().all(|diagnostic| diagnostic.code == "D2112"));
            package
        } else {
            package(&body)
        };
        let original = package.clone();
        let diagnostics = match Program::new(&package) {
            Err(CompileError::Unimplemented(diagnostics)) => diagnostics,
            _ => panic!("an authored transform key must refuse load: {key}"),
        };
        assert_eq!(diagnostics, Program::unimplemented(&package));
        assert_eq!(diagnostics.len(), 1, "{key}: {diagnostics:?}");
        assert_eq!(diagnostics[0].code, "R7403");
        assert!(diagnostics[0].message.contains(key));
        assert_eq!(diagnostics[0].file, "pages/home.dsn");
        assert_eq!(diagnostics[0].identity.as_deref(), Some(format!("pages/home.dsn#home@{key}").as_str()));
        assert!(diagnostics[0].location.is_some());
        assert!(Program::for_canvas(&package, &[]).roots.contains_key("pages/home.dsn#home"));
        assert_eq!(package, original, "refusal and canvas compilation preserve the authored document");
    }

    let data = package(
        "  geometry.size: 40\n  geometry.position: relative\n  geometry.position.x: 10\n  state.derived: { $stored = { geometry.transform.scale: 2 }, $path = geometry.transform.scale, $border = { width: 1 } }\n  appearance.border: $border\n",
    );
    assert!(Program::unimplemented(&data).is_empty(), "record keys and paths are design data");
    assert!(Program::new(&data).is_ok());
}

fn draw(package: &Package) -> TickOutput {
    let mut engine = Engine::with_program(Box::new(Running::new(package).unwrap()));
    engine.send(Message {
        t: 1.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: test_host::environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    match engine.send(Message { t: 2.0, body: MessageBody::Tick }) {
        Reply::Tick(out) => *out,
        other => panic!("a tick must return its output: {other:?}"),
    }
}

fn fills(layer: &Layer, out: &mut Vec<Rgba8>) {
    for part in &layer.parts {
        match &part.kind {
            PartKind::Layer(layer) => fills(layer, out),
            PartKind::Rect(rect) => {
                if let Some(Paint::Solid(color)) = rect.fill {
                    out.push(color);
                }
            }
            _ => {}
        }
    }
}

#[test]
fn resolved_spread_transforms_report_runtime_refusal_without_identity_projection() {
    for (key, value) in [
        ("geometry.transform.translate.x", "20"),
        ("geometry.transform.scale", "2"),
        ("geometry.transform.rotate", "45deg"),
        ("geometry.transform.scale", "none"),
    ] {
        let package = package(&format!(
            "  geometry.size: 100\n  layout.flow: free\n  appearance.fill.color: #0000FF\n  state.derived: {{ $config = {{ {key}: {value} }} }}\n  thing moving\n    geometry.size: 40\n    appearance.fill.color: #FF0000\n    structure.spread: $config\n"
        ));
        assert!(Program::unimplemented(&package).is_empty(), "a spread's data is checked when resolved");
        let out = draw(&package);
        let mut colors = Vec::new();
        fills(&out.frame.as_ref().expect("launch draws a frame").root, &mut colors);
        assert!(colors.contains(&Rgba8::new(0, 0, 255, 255)), "the valid parent still draws");
        if value == "none" {
            assert!(
                out.diagnostics.is_empty(),
                "an absent transform has no diagnostic: {:?}",
                out.diagnostics
            );
            assert!(colors.contains(&Rgba8::new(255, 0, 0, 255)));
        } else {
            assert!(
                out.diagnostics.iter().any(|diagnostic| diagnostic.code == "R7403"
                    && diagnostic.message.contains("geometry.transform")),
                "a resolved transform must not silently become identity: {:?}",
                out.diagnostics
            );
            assert!(!colors.contains(&Rgba8::new(255, 0, 0, 255)), "the unsupported child has no projection");
        }
    }
}
