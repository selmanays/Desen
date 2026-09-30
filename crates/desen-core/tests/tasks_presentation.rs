//! The trial authors its presentation. This probe substitutes explicit test
//! content for its 21 behavioral properties while A5 is implemented; it is
//! not acceptance of the Tasks application's backend or action lifecycle.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use std::path::Path;

use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply};
use desen_core::syntax::document::Member;
use desen_core::syntax::{format_package, parse_package};
use desen_core::value::{Color, Value};
use desen_frame::{Launch, Layer, Load, Message, MessageBody, PartKind};
use desen_render_cpu::Renderer;

const ROOT: &str = "screens/tasks-app.dsn#tasks-app";

fn text_parts(layer: &Layer) -> usize {
    layer
        .parts
        .iter()
        .map(|part| match &part.kind {
            PartKind::Text(text) => usize::from(!text.glyphs.is_empty()),
            PartKind::Layer(child) => text_parts(child),
            _ => 0,
        })
        .sum()
}

fn presentation_archive() -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../trials/tasks/tasks.desen");
    let files: Vec<_> = ["package.dsn", "contract.dsn", "pages/tasks-app.dsn"]
        .into_iter()
        .map(|name| (name.to_string(), std::fs::read(root.join(name)).unwrap()))
        .collect();
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let mut package = package.unwrap();
    let mut omitted = 0;
    for tree in &mut package.pages.get_mut("tasks-app").unwrap().trees {
        for thing in &mut tree.things {
            thing.properties.retain(|(_, member)| {
                if member.value.is_plain() {
                    true
                } else {
                    omitted += 1;
                    false
                }
            });
            let text = match thing.name.as_str() {
                "add" => Some("Add"),
                "message" => Some("Enter a title."),
                "reason" => Some("The server could not be reached."),
                "row" => Some("Prepared task"),
                _ => None,
            };
            if let Some(text) = text {
                thing.properties.push(("content.text.value".into(), Member::new(Value::text(text))));
            }
            if thing.name == "title" {
                thing.properties.push(("input.value".into(), Member::new(Value::text(""))));
                thing.properties.push((
                    "appearance.border.color".into(),
                    Member::new(Value::Color(Color { r: 208, g: 208, b: 208, a: 255 })),
                ));
            }
        }
    }
    assert_eq!(omitted, 21, "the presentation probe leaves the full behavioral contract to A5/A6");
    Archive::from_entries(
        format_package(&package)
            .into_iter()
            .map(|(path, text)| Entry { path, bytes: text.into_bytes() })
            .collect(),
    )
    .unwrap()
    .to_bytes()
}

#[test]
fn the_tasks_presentation_is_measured_and_painted_without_missing_design_values() {
    let mut engine = Engine::new();
    let Reply::Load(result) = engine.send(Message {
        t: 0.0,
        body: MessageBody::Load(Load { archive: presentation_archive(), hash: None, bindings: None }),
    }) else {
        panic!("load result expected")
    };
    assert!(result.ok, "{:?}", result.diagnostics);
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
    let Reply::Tick(out) = engine.send(Message { t: 2.0, body: MessageBody::Tick }) else { panic!() };
    assert!(out.diagnostics.is_empty(), "the authored presentation must be complete: {:?}", out.diagnostics);
    let frame = out.frame.unwrap();
    let mut pixels = vec![0; frame.size.width as usize * frame.size.height as usize * 4];
    let mut renderer = Renderer::new();
    let report = renderer.render(&frame, &mut pixels).unwrap();
    assert!(report.skipped.is_empty(), "{report:?}");
    assert!(renderer.glyph_count() > 0, "the trial's explicit typography produces actual glyphs");
    assert_eq!(text_parts(&frame.root), 9, "every display slot produces actual text commands");
    for path in [
        "heading",
        "form/title",
        "form/add",
        "message",
        "loading",
        "empty",
        "failed/reason",
        "failed/retry",
        "list/row",
    ] {
        let thing = engine.find(&format!("{ROOT}/{path}")).unwrap();
        let bounds = engine.bounds(thing).unwrap();
        assert!(
            bounds.width > 0.0 && bounds.height > 0.0,
            "{path} must have authored, measured geometry: {bounds:?}"
        );
        let inset = if path == "form/add" { 4.0 } else { 0.0 };
        let painted = ((bounds.y + inset).floor().max(0.0) as u32
            ..(bounds.bottom() - inset).ceil().min(f64::from(frame.size.height)) as u32)
            .any(|y| {
                ((bounds.x + inset).floor().max(0.0) as u32
                    ..(bounds.right() - inset).ceil().min(f64::from(frame.size.width)) as u32)
                    .any(|x| {
                        let at = (y as usize * frame.size.width as usize + x as usize) * 4;
                        let rgba = &pixels[at..at + 4];
                        rgba[3] > 0
                            && if path == "form/add" {
                                rgba[0] > 240 && rgba[1] > 240 && rgba[2] > 240
                            } else {
                                rgba[1] < 230
                            }
                    })
            });
        assert!(painted, "{path} must actually paint, not merely have a semantic label");
    }
}
