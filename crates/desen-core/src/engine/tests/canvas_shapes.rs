//! BASE-compatible public-engine canvas regressions; no new API imports.
use super::*;
use crate::base::archive::{Archive, Entry};
use desen_frame::{Command, Resource};

const MANIFEST: &str =
    "desen 1\n\npackage test/canvas\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0, 1, 8, 6, 0, 0, 0, 27,
    224, 20, 180, 0, 0, 0, 18, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 12, 25, 254, 255, 7, 0,
    35, 233, 5, 251, 112, 149, 157, 98, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
fn loaded(body: &str, assets: &[(&str, &[u8])]) -> Engine {
    let mut entries = vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry {
            path: "pages/app.dsn".into(),
            bytes: format!("page app\n\nthing app\n  structure.screen: true\n{body}").into_bytes(),
        },
    ];
    entries.extend(assets.iter().map(|(path, bytes)| Entry { path: (*path).into(), bytes: bytes.to_vec() }));
    let mut engine = Engine::new();
    let Reply::Load(reply) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load {
            archive: Archive::from_entries(entries).unwrap().to_bytes(),
            hash: None,
            bindings: None,
        }),
    }) else {
        panic!("actual Load reply")
    };
    assert!(reply.ok, "{:?}", reply.diagnostics);
    engine.send(launch(2.0, 300.0, 200.0));
    engine
}
#[test]
fn canvas_rect_ellipse_line_and_curve_reach_real_paths_in_authored_order() {
    let mut engine = loaded(
        "  geometry.size: 200\n  content.canvas: [{ kind: rect, x: 2, y: 3, width: 20, height: 10, radius: 3, fill: #FF0000 }, { kind: ellipse, x: 30, y: 2, width: 20, height: 10, fill: #00FF00 }, { kind: line, x: 3, y: 40, x2: 70, y2: 60, stroke: #0000FF, stroke-width: 2 }, { kind: curve, x: 1, y: 2, data: \"M0 0 Q10 20 20 0\", stroke: #FFFF00 }]\n",
        &[],
    );
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let paths: Vec<_> = frame_parts(&out)
        .into_iter()
        .filter_map(|part| if let PartKind::Path(p) = part { Some(p) } else { None })
        .collect();
    assert_eq!(paths.len(), 4, "all four actual canvas primitives must reach Frame");
    assert!(matches!(paths[0].fill, Some(FramePaint::Solid(Rgba8 { r: 255, g: 0, b: 0, a: 255 }))));
    assert!(
        paths[0].commands.iter().any(|command| matches!(command, Command::Conic(_, _, _))),
        "rounded rect uses real rational corners"
    );
    assert!(paths[1].commands.iter().filter(|c| matches!(c, Command::Conic(_, _, _))).count() >= 4);
    assert!(paths[2].fill.is_none());
    assert_eq!(paths[2].stroke.as_ref().unwrap().width, 2.0);
    assert!(paths[3].commands.iter().any(|c| matches!(c, Command::Quad(_, _))));
    assert_eq!(engine.pipeline().things().count(), 1, "Shape records are not extra mounted Things");
}
#[test]
fn canvas_label_shapes_the_exact_authored_package_font_bytes() {
    let bytes = crate::text::bundled::MONO_REGULAR_BYTES;
    let mut engine = loaded(
        "  geometry.size: 120\n  content.canvas: [{ kind: label, x: 7, y: 9, label: \"M\", font: editorial, size: 24, fill: #123456, stroke: #FFFFFF, stroke-width: 1 }]\n",
        &[("assets/fonts/editorial/400.ttf", bytes)],
    );
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let face =
        crate::text::Face::new(crate::text::Font::from_shared(std::sync::Arc::from(bytes)).unwrap(), &[])
            .unwrap();
    let wanted = face.outline(face.glyph_index('M').unwrap()).unwrap();
    assert!(
        out.frame
            .as_ref()
            .unwrap()
            .resources
            .add
            .iter()
            .any(|resource| matches!(resource,Resource::Glyph(glyph) if glyph.commands==wanted)),
        "the label's real package glyph is required"
    );
    let text = frame_parts(&out)
        .into_iter()
        .find_map(|part| if let PartKind::Text(text) = part { Some(text) } else { None })
        .unwrap();
    assert_eq!(text.size, 24.0);
    assert_eq!(text.glyphs[0].x, 7.0);
    assert!(text.stroke.is_some());
}
#[test]
fn canvas_picture_emits_the_actual_shared_image_stretched_to_its_box() {
    let mut engine = loaded(
        "  geometry.size: 100\n  content.canvas: [{ kind: picture, x: 4, y: 5, width: 30, height: 20, picture: sample }]\n",
        &[("assets/images/sample.png", PNG)],
    );
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let image = frame_parts(&out)
        .into_iter()
        .find_map(|part| if let PartKind::Image(image) = part { Some(image) } else { None });
    assert!(image.is_some(), "the authored canvas picture must reach a real image part");
    let image = image.unwrap();
    assert_eq!((image.dest.x, image.dest.y, image.dest.width, image.dest.height), (4.0, 5.0, 30.0, 20.0));
    assert!(
        out.frame.as_ref().unwrap().resources.add.iter().any(
            |resource| matches!(resource,Resource::Image(pixels) if pixels.width==3 && pixels.height==1)
        )
    );
}
#[test]
fn canvas_fit_uses_the_union_of_shape_bounds_and_the_origin() {
    let mut engine = loaded(
        "  geometry.size.width: fit\n  geometry.size.height: fit\n  content.canvas: [{ kind: rect, x: -10, y: -5, width: 30, height: 20, fill: #FF0000 }, { kind: rect, x: 40, y: 35, width: 10, height: 10, fill: #00FF00 }]\n",
        &[],
    );
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let thing = engine.pipeline().things().next().unwrap();
    let actual = engine.bounds(thing).unwrap();
    assert_eq!(
        (actual.width, actual.height),
        (60.0, 50.0),
        "canvas fits real authored bounds, not an invented viewport"
    );
}
#[test]
fn canvas_coexists_in_image_vector_canvas_text_content_order() {
    let mut engine = loaded(
        "  geometry.size: 100\n  content.image.source: sample\n  content.vector.path: \"M0 0 L10 0 L10 10 Z\"\n  content.vector.fill: #FF0000\n  content.canvas: [{ kind: rect, width: 5, height: 5, fill: #00FF00 }]\n  content.text.value: \"T\"\n",
        &[("assets/images/sample.png", PNG)],
    );
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let parts = frame_parts(&out);
    let kinds: Vec<_> = parts
        .iter()
        .filter_map(|part| match part {
            PartKind::Image(_) => Some("image"),
            PartKind::Path(path) => match path.fill {
                Some(FramePaint::Solid(Rgba8 { r: 255, g: 0, b: 0, .. })) => Some("vector"),
                Some(FramePaint::Solid(Rgba8 { r: 0, g: 255, b: 0, .. })) => Some("canvas"),
                _ => None,
            },
            PartKind::Text(_) => Some("text"),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, vec!["image", "vector", "canvas", "text"]);
}
#[test]
fn canvas_opacity_is_one_composited_shape_not_alpha_twice_on_fill_and_stroke() {
    fn has(layer: &Layer) -> bool {
        layer.parts.iter().any(|part|if let PartKind::Layer(child)=&part.kind {
        (child.opacity==0.25 && child.parts.iter().any(|part|matches!(&part.kind,PartKind::Path(p) if p.fill.is_some() && p.stroke.is_some()))) || has(child)
    } else {false})
    }
    let mut engine = loaded(
        "  geometry.size: 100\n  content.canvas: [{ kind: rect, width: 20, height: 20, fill: #FF0000, stroke: #0000FF, stroke-width: 4, opacity: 0.25 }]\n",
        &[],
    );
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert!(
        has(&out.frame.as_ref().unwrap().root),
        "shape opacity groups its real fill and stroke exactly once"
    );
}
