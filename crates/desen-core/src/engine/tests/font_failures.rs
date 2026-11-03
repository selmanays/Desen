//! Existing Engine/Frame/Font APIs; no new shaping error fields are imported.
use super::*;
use crate::base::archive::{Archive, Entry};
use crate::text::{Face, Font};
use desen_frame::Rgba8;
use std::sync::Arc;

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_be_bytes()).collect()
}
fn put32(bytes: &mut [u8], at: usize, value: usize) {
    bytes[at..at + 4].copy_from_slice(&(value as u32).to_be_bytes());
}
fn bounded_recursive_font() -> Vec<u8> {
    let original = crate::text::bundled::MONO_REGULAR_BYTES;
    let face = Face::new(Font::from_shared(Arc::from(original)).unwrap(), &[]).unwrap();
    let a = face.glyph_index('A').unwrap().0;
    // A valid context format3 invokes its own lookup only for A. This is a
    // bounded dynamic shaping failure, not malformed sfnt/table admission.
    let context = words(&[3, 1, 1, 12, 0, 0, 1, 1, a]);
    let script = words(&[1, 0x6c61, 0x746e, 8, 4, 0, 0, 0xffff, 1, 0]);
    let feature = words(&[1, 0x726c, 0x6967, 8, 0, 1, 0]);
    let mut lookup = words(&[1, 4, 5, 0, 1, 8]);
    lookup.extend(context);
    let mut gsub = words(&[1, 0, 10, (10 + script.len()) as u16, (10 + script.len() + feature.len()) as u16]);
    gsub.extend(script);
    gsub.extend(feature);
    gsub.extend(lookup);
    let count = u16::from_be_bytes(original[4..6].try_into().unwrap()) as usize;
    let mut tables = std::collections::BTreeMap::new();
    for index in 0..count {
        let at = 12 + index * 16;
        let tag: [u8; 4] = original[at..at + 4].try_into().unwrap();
        let offset = u32::from_be_bytes(original[at + 8..at + 12].try_into().unwrap()) as usize;
        let length = u32::from_be_bytes(original[at + 12..at + 16].try_into().unwrap()) as usize;
        tables.insert(tag, original[offset..offset + length].to_vec());
    }
    tables.insert(*b"GSUB", gsub);
    let mut bytes = vec![0; 12 + tables.len() * 16];
    put32(&mut bytes, 0, 0x10000);
    bytes[4..6].copy_from_slice(&(tables.len() as u16).to_be_bytes());
    for (index, (tag, data)) in tables.into_iter().enumerate() {
        let at = 12 + index * 16;
        bytes[at..at + 4].copy_from_slice(&tag);
        let offset = bytes.len();
        put32(&mut bytes, at + 8, offset);
        put32(&mut bytes, at + 12, data.len());
        bytes.extend(data);
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
    }
    bytes
}
fn failure_case(kind: u8) {
    let display = match kind {
        0 => "  content.text.value: $bad ? \"A\" : \"B\"\n  content.text.font: faulty\n",
        1 => {
            "  content.text.value: $bad ? \"A\" : \"B\"\n  content.text.runs: [{ start: 0, end: 1, font: faulty }]\n"
        }
        _ => "  content.canvas: [{ kind: label, label: $bad ? \"A\" : \"B\", font: faulty, size: 30 }]\n",
    };
    let page = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #00FF00\n  state.local: {{ $bad = false }}\n  interaction.pointer.click: toggle $bad\n{display}"
    );
    let source = page.as_bytes().to_vec();
    let entries = vec![
        Entry { path: "package.dsn".into(), bytes: b"desen 1\n\npackage test/shaping-failure\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n".to_vec() },
        Entry { path: "pages/app.dsn".into(), bytes: source },
        Entry { path: "assets/fonts/faulty/400.ttf".into(), bytes: bounded_recursive_font() },
    ];
    let mut engine = Engine::new();
    let Reply::Load(result) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load {
            archive: Archive::from_entries(entries).unwrap().to_bytes(),
            hash: None,
            bindings: None,
        }),
    }) else {
        panic!("actual load reply")
    };
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 300.0, 240.0));
    let good = tick(&mut engine, 3.0);
    assert!(good.diagnostics.is_empty(), "{:?}", good.diagnostics);
    assert!(
        frame_parts(&good).iter().any(|part| matches!(part, PartKind::Text(text) if !text.glyphs.is_empty()))
    );
    click(&mut engine, 4.0, 10, 20.0, 20.0);
    let failed = tick(&mut engine, 5.0);
    assert!(
        failed.diagnostics.iter().any(|diagnostic| diagnostic.code == "R7215"),
        "the actual shaping failure must be reported: {:?}",
        failed.diagnostics
    );
    assert!(failed.frame.is_some(), "unrelated valid drawing must continue");
    assert!(
        !frame_parts(&failed)
            .iter()
            .any(|part| matches!(part, PartKind::Text(text) if !text.glyphs.is_empty())),
        "neither stale B nor a partial/fallback A glyph may escape the failed owner"
    );
    assert!(frame_parts(&failed).iter().any(|part| matches!(part, PartKind::Rect(rect)
        if rect.fill == Some(desen_frame::Paint::Solid(Rgba8::new(0, 255, 0, 255))))));
    // The real handler state remains true; shaping failure never rewrites the
    // source value or the text. The second actual click repairs the same owner.
    assert_eq!(engine.state("screens/app.dsn#app", "bad"), Some(crate::value::Value::Boolean(true)));
    click(&mut engine, 6.0, 20, 20.0, 20.0);
    let recovered = tick(&mut engine, 7.0);
    assert!(recovered.diagnostics.is_empty(), "{:?}", recovered.diagnostics);
    assert!(
        frame_parts(&recovered)
            .iter()
            .any(|part| matches!(part, PartKind::Text(text) if !text.glyphs.is_empty()))
    );
}
#[test]
fn dynamic_plain_shaping_failure_keeps_source_and_other_drawing_then_recovers() {
    failure_case(0);
}
#[test]
fn dynamic_rich_shaping_failure_keeps_source_and_other_drawing_then_recovers() {
    failure_case(1);
}
#[test]
fn dynamic_canvas_label_shaping_failure_keeps_source_and_other_drawing_then_recovers() {
    failure_case(2);
}

#[test]
fn bundled_emoji_emits_the_exact_approved_font_palette_layers() {
    let entries = vec![
        Entry { path: "package.dsn".into(), bytes: b"desen 1\n\npackage test/bundled-emoji\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n".to_vec() },
        Entry { path: "pages/app.dsn".into(), bytes: "page app\n\nthing app\n  structure.screen: true\n  content.text.value: \"😀\"\n  content.text.font: emoji\n".as_bytes().to_vec() },
    ];
    let mut engine = Engine::new();
    let Reply::Load(result) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load {
            archive: Archive::from_entries(entries).unwrap().to_bytes(),
            hash: None,
            bindings: None,
        }),
    }) else {
        panic!("actual load reply")
    };
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 300.0, 200.0));
    let out = tick(&mut engine, 3.0);
    let layers = out
        .frame
        .as_ref()
        .and_then(|frame| {
            frame.resources.add.iter().find_map(|resource| match resource {
                desen_frame::Resource::Glyph(glyph) => glyph.color_layers.as_ref(),
                _ => None,
            })
        })
        .expect("the actual bundled emoji must reach its Frame color resource");
    // Exact approved OpenMoji16 SHA34ecd539...: cmap U+1F600→2117,
    // COLR glyphs21856/21852/21853/21857/21854/21855/21858/21859,
    // CPAL indices32/34/27/3/3/3/3/3, read independently from the SFNT tables.
    assert_eq!(layers.len(), 8);
    assert_eq!(
        layers.iter().map(|layer| layer.color).collect::<Vec<_>>(),
        vec![
            desen_frame::LayerColor::Rgba(Rgba8::new(252, 234, 43, 255)),
            desen_frame::LayerColor::Rgba(Rgba8::new(255, 255, 255, 255)),
            desen_frame::LayerColor::Rgba(Rgba8::new(234, 90, 71, 255)),
            desen_frame::LayerColor::Rgba(Rgba8::new(0, 0, 0, 255)),
            desen_frame::LayerColor::Rgba(Rgba8::new(0, 0, 0, 255)),
            desen_frame::LayerColor::Rgba(Rgba8::new(0, 0, 0, 255)),
            desen_frame::LayerColor::Rgba(Rgba8::new(0, 0, 0, 255)),
            desen_frame::LayerColor::Rgba(Rgba8::new(0, 0, 0, 255)),
        ]
    );
    assert!(layers.iter().all(|layer| !layer.commands.is_empty()));
    assert!(
        frame_parts(&out).iter().any(|part| matches!(part, PartKind::Text(text) if !text.glyphs.is_empty()))
    );
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}

#[test]
fn dynamic_canvas_failure_preserves_other_shapes_in_the_same_canvas_then_recovers() {
    const PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0, 1, 8, 6, 0, 0, 0,
        27, 224, 20, 180, 0, 0, 0, 18, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 12, 25, 254,
        255, 7, 0, 35, 233, 5, 251, 112, 149, 157, 98, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let page = r#"page app

thing app
  structure.screen: true
  geometry.size: 200
  state.local: { $bad = false }
  interaction.pointer.click: toggle $bad
  content.canvas: [{ kind: rect, x: 3, y: 4, width: 12, height: 8, fill: #123456 }, { kind: label, x: 20, y: 5, label: "B", font: faulty, size: 18 }, { kind: label, x: 45, y: 5, label: $bad ? "A" : "B", font: faulty, size: 30 }, { kind: picture, x: 5, y: 45, width: 30, height: 20, picture: sample }, { kind: ellipse, x: 75, y: 35, width: 11, height: 9, fill: #654321 }]
"#;
    let entries = vec![
        Entry { path: "package.dsn".into(), bytes: b"desen 1\n\npackage test/canvas-local-failure\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n".to_vec() },
        Entry { path: "pages/app.dsn".into(), bytes: page.as_bytes().to_vec() },
        Entry { path: "assets/fonts/faulty/400.ttf".into(), bytes: bounded_recursive_font() },
        Entry { path: "assets/images/sample.png".into(), bytes: PNG.to_vec() },
    ];
    let mut engine = Engine::new();
    let Reply::Load(result) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load {
            archive: Archive::from_entries(entries).unwrap().to_bytes(),
            hash: None,
            bindings: None,
        }),
    }) else {
        panic!("actual Load reply")
    };
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 300.0, 240.0));
    let good = tick(&mut engine, 3.0);
    assert!(good.diagnostics.is_empty(), "{:?}", good.diagnostics);
    assert_eq!(frame_parts(&good).iter().filter(|p| matches!(p, PartKind::Text(_))).count(), 2);
    assert!(good.frame.as_ref().unwrap().resources.add.iter().any(|resource|
        matches!(resource, desen_frame::Resource::Image(image) if image.width == 3 && image.height == 1)));
    click(&mut engine, 4.0, 10, 20.0, 20.0);
    let failed = tick(&mut engine, 5.0);
    assert!(failed.diagnostics.iter().any(|d| d.code == "R7215"), "{:?}", failed.diagnostics);
    let mut surviving = Vec::new();
    for part in frame_parts(&failed) {
        match part {
            PartKind::Path(path)
                if path.fill == Some(desen_frame::Paint::Solid(Rgba8::new(0x12, 0x34, 0x56, 255))) =>
            {
                surviving.push("rect")
            }
            PartKind::Text(text) if text.size == 18.0 && !text.glyphs.is_empty() => {
                surviving.push("good-label")
            }
            PartKind::Image(image)
                if (image.dest.x, image.dest.y, image.dest.width, image.dest.height)
                    == (5.0, 45.0, 30.0, 20.0) =>
            {
                surviving.push("picture")
            }
            PartKind::Path(path)
                if path.fill == Some(desen_frame::Paint::Solid(Rgba8::new(0x65, 0x43, 0x21, 255))) =>
            {
                surviving.push("ellipse")
            }
            PartKind::Text(text) => {
                assert!(text.glyphs.is_empty(), "failed label must not publish stale or partial glyphs")
            }
            _ => {}
        }
    }
    assert_eq!(
        surviving,
        vec!["rect", "good-label", "picture", "ellipse"],
        "a failed label must preserve the other actual owners in the SAME Canvas, including later entries"
    );
    assert_eq!(engine.state("screens/app.dsn#app", "bad"), Some(crate::value::Value::Boolean(true)));
    click(&mut engine, 6.0, 20, 20.0, 20.0);
    let recovered = tick(&mut engine, 7.0);
    assert!(recovered.diagnostics.is_empty(), "{:?}", recovered.diagnostics);
    assert_eq!(frame_parts(&recovered).iter().filter(|p| matches!(p, PartKind::Text(_))).count(), 2);
}
