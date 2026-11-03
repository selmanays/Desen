//! Uses the existing public Engine Load/Launch/Tick/Frame and Font/Face APIs.
//! The isolated producer base needs the sealed package-font candidate first;
//! the second test additionally needs the sealed Canvas candidate.
use super::*;
use crate::base::archive::{Archive, Entry};
use crate::text::{Face, Font};
use desen_frame::{LayerColor, Resource, Rgba8};
use std::sync::Arc;

fn be16(out: &mut Vec<u8>, n: u16) {
    out.extend(n.to_be_bytes());
}
fn put32(out: &mut [u8], at: usize, n: usize) {
    out[at..at + 4].copy_from_slice(&(n as u32).to_be_bytes());
}
fn color_font() -> (Vec<u8>, Vec<desen_frame::Command>, Vec<desen_frame::Command>) {
    let original = crate::text::bundled::MONO_REGULAR_BYTES;
    let face = Face::new(Font::from_shared(Arc::from(original)).unwrap(), &[]).unwrap();
    let base = face.glyph_index('M').unwrap();
    let first = face.glyph_index('A').unwrap();
    let second = face.glyph_index('B').unwrap();
    let mut colr = Vec::new();
    for n in [0, 1, 0, 14, 0, 20, 2, base.0, 0, 2, first.0, 0, second.0, 0xffff] {
        be16(&mut colr, n);
    }
    let mut cpal = Vec::new();
    for n in [0, 1, 1, 1, 0, 14, 0] {
        be16(&mut cpal, n);
    }
    cpal.extend([40, 70, 210, 128]);
    let n = u16::from_be_bytes(original[4..6].try_into().unwrap()) as usize;
    let mut tables = std::collections::BTreeMap::new();
    for i in 0..n {
        let p = 12 + i * 16;
        let tag: [u8; 4] = original[p..p + 4].try_into().unwrap();
        let at = u32::from_be_bytes(original[p + 8..p + 12].try_into().unwrap()) as usize;
        let len = u32::from_be_bytes(original[p + 12..p + 16].try_into().unwrap()) as usize;
        tables.insert(tag, original[at..at + len].to_vec());
    }
    tables.insert(*b"COLR", colr);
    tables.insert(*b"CPAL", cpal);
    let mut bytes = vec![0; 12 + tables.len() * 16];
    put32(&mut bytes, 0, 0x10000);
    bytes[4..6].copy_from_slice(&(tables.len() as u16).to_be_bytes());
    for (i, (tag, data)) in tables.into_iter().enumerate() {
        let p = 12 + i * 16;
        bytes[p..p + 4].copy_from_slice(&tag);
        let at = bytes.len();
        put32(&mut bytes, p + 8, at);
        put32(&mut bytes, p + 12, data.len());
        bytes.extend(data);
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
    }
    (bytes, face.outline(first).unwrap(), face.outline(second).unwrap())
}
fn painted(page: &[u8]) -> (TickOutput, Vec<desen_frame::Command>, Vec<desen_frame::Command>) {
    let (bytes, first, second) = color_font();
    let entries = vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/color-font\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                    .to_vec(),
        },
        Entry { path: "pages/app.dsn".into(), bytes: page.to_vec() },
        Entry { path: "assets/fonts/colorful/400.ttf".into(), bytes },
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
        panic!("actual load result")
    };
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 300.0, 200.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    (out, first, second)
}
fn assert_layers(out: &TickOutput, first: &[desen_frame::Command], second: &[desen_frame::Command]) {
    let frame = out.frame.as_ref().expect("actual frame");
    let layers = frame
        .resources
        .add
        .iter()
        .find_map(|resource| match resource {
            Resource::Glyph(g) => g.color_layers.as_ref(),
            _ => None,
        })
        .expect("COLR layers must reach the same real Frame Glyph resource");
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0].commands, first);
    assert_eq!(layers[1].commands, second);
    assert_eq!(layers[0].color, LayerColor::Rgba(Rgba8::new(210, 70, 40, 128)));
    assert_eq!(layers[1].color, LayerColor::Foreground);
    assert!(
        frame_parts(out).iter().any(|p| matches!(p,PartKind::Text(t)if !t.glyphs.is_empty())),
        "actual text must reference the resource"
    );
}
#[test]
fn package_colr0_default_palette_and_foreground_reach_frame() {
    let(out,a,b)=painted(b"page app\n\nthing app\n  structure.screen: true\n  content.text.value: \"M\"\n  content.text.font: colorful\n");
    assert_layers(&out, &a, &b);
}
#[test]
fn canvas_label_uses_the_same_package_colr0_glyph_source() {
    let(out,a,b)=painted(b"page app\n\nthing app\n  structure.screen: true\n  content.canvas: [{ kind: label, x: 0, y: 0, label: \"M\", font: colorful, size: 30 }]\n");
    assert_layers(&out, &a, &b);
}
