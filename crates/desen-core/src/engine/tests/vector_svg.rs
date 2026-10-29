//! Public Engine -> immutable SVG source -> real native layers/path/CPU pixels.
use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};
fn svg(body: &str, view_box: &str) -> String {
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{view_box}\">{body}</svg>")
}
fn scene(properties: &str, assets: &[(&str, String)]) -> (Engine, TickOutput) {
    scene_inner(properties, assets, false)
}
fn scene_inner(properties: &str, assets: &[(&str, String)], with_child: bool) -> (Engine, TickOutput) {
    let child = if with_child {
        "\n    thing child\n      geometry.position.x: 110\n      geometry.size: 5\n      appearance.fill.color: #FF9900\n"
    } else {
        ""
    };
    let source = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size: 200\n  state.local: {{ $shown = true }}\n  interaction.keyboard.key(\"x\"): set $shown = false\n\n  thing shape\n    existence.mounted: $shown\n    geometry.position.x: 10\n    geometry.position.y: 10\n{properties}{child}"
    );
    let mut entries = vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "pages/app.dsn".into(), bytes: source.into_bytes() },
    ];
    for (path, data) in assets {
        entries.push(Entry { path: format!("assets/vectors/{path}.svg"), bytes: data.as_bytes().to_vec() });
    }
    let mut engine = Engine::new();
    let Reply::Load(load) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load {
            archive: Archive::from_entries(entries).unwrap().to_bytes(),
            hash: None,
            bindings: None,
        }),
    }) else {
        panic!("actual source load")
    };
    assert!(load.ok && load.diagnostics.is_empty(), "{:?}", load.diagnostics);
    engine.send(launch(2.0, 200.0, 200.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    (engine, out)
}
fn paths(out: &TickOutput) -> Vec<desen_frame::PathPart> {
    frame_parts(out)
        .into_iter()
        .filter_map(|p| if let PartKind::Path(p) = p { Some(p) } else { None })
        .collect()
}
fn pixels(out: &TickOutput) -> Vec<u8> {
    let mut p = vec![0; 200 * 200 * 4];
    let report = desen_render_cpu::Renderer::new()
        .render(out.frame.as_ref().expect("real source Frame"), &mut p)
        .unwrap();
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    p
}
fn pixel(p: &[u8], x: usize, y: usize) -> [u8; 4] {
    p[(y * 200 + x) * 4..(y * 200 + x + 1) * 4].try_into().unwrap()
}
#[test]
fn svg_source_keeps_every_path_and_fits_the_actual_nonzero_viewbox() {
    let asset = svg(
        "<path d=\"M10 20H30V40H10Z\" fill=\"#f00\"/><path d=\"M30 20H50V40H30Z\" fill=\"#00f\"/>",
        "10 20 40 20",
    );
    let (_, out) = scene("    geometry.size: 100\n    content.vector.source: logo\n", &[("logo", asset)]);
    assert_eq!(paths(&out).len(), 2, "all actual source paths are native, not first-path extraction");
    let p = pixels(&out);
    assert_eq!(pixel(&p, 20, 50), [255, 0, 0, 255]);
    assert_eq!(pixel(&p, 80, 50), [0, 0, 255, 255]);
    assert_eq!(pixel(&p, 20, 20), [0; 4]);
}
#[test]
fn svg_current_color_and_width_override_preserve_asset_stroke_metadata() {
    let asset = svg(
        "<g fill=\"currentColor\" stroke=\"#00f\" stroke-width=\"1\" stroke-miterlimit=\"8\" stroke-dasharray=\"6px 3px\" stroke-dashoffset=\"2\"><path d=\"M10 10H40V40H10Z\"/><path d=\"M50 10H80V40H50Z\" fill=\"#f00\"/></g>",
        "0 0 100 100",
    );
    let (_, out) = scene(
        "    geometry.size: 100\n    content.vector.source: logo\n    content.vector.fill: #00FF00\n    content.vector.stroke.width: 4\n",
        &[("logo", asset)],
    );
    let p = paths(&out);
    assert_eq!(p.len(), 2, "real SVG source shape admission");
    assert_eq!(p[0].fill, Some(FramePaint::Solid(rgba(0x00FF00))));
    assert_eq!(p[1].fill, Some(FramePaint::Solid(rgba(0xFF0000))));
    for path in &p {
        let stroke = path.stroke.as_ref().unwrap();
        assert_eq!((stroke.width, stroke.miter, stroke.offset), (4.0, 8.0, 2.0));
        assert_eq!(stroke.paint, FramePaint::Solid(rgba(0x0000FF)));
        assert_eq!(stroke.dash, [6.0, 3.0]);
    }
    let p = pixels(&out);
    assert_eq!(pixel(&p, 35, 35), [0, 255, 0, 255]);
    assert_eq!(pixel(&p, 75, 35), [255, 0, 0, 255]);
}
#[test]
fn svg_group_opacity_is_applied_after_its_overlapping_transformed_children() {
    let asset = svg(
        "<g opacity=\"0.5\" transform=\"translate(10,10)\"><rect width=\"40\" height=\"40\" fill=\"#f00\"/><rect x=\"20\" width=\"40\" height=\"40\" fill=\"#f00\"/></g>",
        "0 0 100 100",
    );
    let (_, out) = scene("    geometry.size: 100\n    content.vector.source: logo\n", &[("logo", asset)]);
    assert_eq!(paths(&out).len(), 2, "both real group children exist before composition checks");
    let p = pixels(&out);
    assert_eq!(pixel(&p, 25, 25), [128, 0, 0, 128]);
    assert_eq!(pixel(&p, 45, 25), [128, 0, 0, 128], "one group opacity, not independent opacity per path");
    assert_eq!(pixel(&p, 15, 15), [0; 4]);
}
#[test]
fn svg_shapes_and_viewbox_natural_fit_use_real_geometry_without_a_window_fallback() {
    let asset = svg(
        "<rect width=\"10\" height=\"10\" fill=\"#f00\"/><circle cx=\"20\" cy=\"5\" r=\"4\" fill=\"#0f0\"/><ellipse cx=\"32\" cy=\"5\" rx=\"6\" ry=\"3\" fill=\"#00f\"/><line x1=\"0\" y1=\"15\" x2=\"8\" y2=\"15\" stroke=\"#f00\"/><polyline points=\"10,12 14,18 18,12\" stroke=\"#0f0\" fill=\"none\"/><polygon points=\"22,12 26,18 30,12\" fill=\"#00f\"/><rect x=\"33\" y=\"12\" width=\"6\" height=\"6\" rx=\"2\" fill=\"#f00\"/>",
        "0 0 40 20",
    );
    let (_, out) = scene(
        "    geometry.size.width: fit\n    geometry.size.height: fit\n    geometry.position.alignment: start\n    appearance.fill.color: #CCCCCC\n    content.vector.source: logo\n",
        &[("logo", asset)],
    );
    assert_eq!(paths(&out).len(), 7, "every supported geometry element reaches the native path channel");
    let box_rect = frame_parts(&out)
        .into_iter()
        .find_map(|p| match p {
            PartKind::Rect(r) if r.fill == Some(FramePaint::Solid(rgba(0xCCCCCC))) => Some(r),
            _ => None,
        })
        .unwrap();
    assert_eq!(box_rect.bounds.height, 20.0);
    assert_eq!(box_rect.bounds.width, 40.0, "actual viewBox fit extent, not window size");
    let p = pixels(&out);
    assert!(p.iter().any(|n| *n != 0));
    let path_asset = svg("<rect width=\"40\" height=\"20\" fill=\"#f00\"/>", "0 0 40 20");
    let (_, plain) = scene(
        "    geometry.size.width: fit\n    geometry.size.height: fit\n    geometry.position.alignment: start\n    content.vector.source: logo\n",
        &[("logo", path_asset)],
    );
    let p = pixels(&plain);
    assert_eq!(pixel(&p, 30, 20), [255, 0, 0, 255]);
    assert_eq!(pixel(&p, 51, 20), [0; 4], "actual viewBox fit ends at x50");
}
#[test]
fn frozen_svg_source_endpoint_keeps_actual_asset_documents_after_unmount() {
    let red = svg("<path d=\"M0 0H100V100H0Z\" fill=\"#f00\"/>", "0 0 100 100");
    let blue = svg("<path d=\"M0 0H100V100H0Z\" fill=\"#00f\"/>", "0 0 100 100");
    let (mut engine, initial) = scene_inner(
        "    geometry.size: 100\n    content.vector.source: red\n    motion.transition.exit.to: { content.vector.source: blue }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n",
        &[("red", red), ("blue", blue)],
        true,
    );
    assert_eq!(paths(&initial).len(), 1, "real mounted source before close");
    assert_eq!(pixel(&pixels(&initial), 30, 30), [255, 0, 0, 255]);
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let out = tick(&mut engine, 62.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    // A source switch is discrete; later physical Frame=None retains the first actual snapshot.
    let shown = if out.frame.is_some() { &out } else { &first };
    assert_eq!(pixel(&pixels(shown), 30, 30), [0, 0, 255, 255]);
    let child = frame_parts(shown)
        .into_iter()
        .find_map(|p| match p {
            PartKind::Rect(r) if r.fill == Some(FramePaint::Solid(rgba(0xFF9900))) => Some(r),
            _ => None,
        })
        .expect("unchanged inert child");
    assert_eq!(child.bounds.width, 5.0);
    let end = tick(&mut engine, 112.0);
    assert!(end.diagnostics.is_empty(), "{:?}", end.diagnostics);
    assert!(paths(&end).is_empty());
}
#[test]
fn svg_validation_rejects_real_unsupported_xml_without_external_resolution() {
    let valid = svg("<path d=\"M0 0H10V10H0Z\" fill=\"#f00\"/>", "0 0 10 10");
    let (_, out) = scene("    geometry.size: 10\n    content.vector.source: logo\n", &[("logo", valid)]);
    assert_eq!(paths(&out).len(), 1, "real native source admission precedes validation subcases");
    for invalid in [
        "<!DOCTYPE svg SYSTEM 'https://example.invalid/a'><svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'/>",
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'><script/></svg>",
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'><path d='M0 0L1 1' fill='url(https://example.invalid/a)'/></svg>",
    ] {
        let archive = Archive::from_entries(vec![
            Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
            Entry {
                path: "pages/app.dsn".into(),
                bytes: b"page app\n\nthing app\n  structure.screen: true\n".to_vec(),
            },
            Entry { path: "assets/vectors/logo.svg".into(), bytes: invalid.as_bytes().to_vec() },
        ])
        .unwrap()
        .to_bytes();
        let Reply::Load(out) = Engine::new()
            .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
        else {
            panic!()
        };
        assert!(!out.ok);
        assert!(out.diagnostics.iter().any(|d| d.code == "D6301"), "{:?}", out.diagnostics);
    }
}
