//! Existing public Engine/Frame/Font/Face APIs; actual loaded outline faults.
use super::*;
use crate::base::archive::{Archive, Entry};
use crate::text::{Face, Font, ShapeOptions, shape};
use desen_frame::{Resource, Rgba8};
use std::sync::Arc;

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_be_bytes()).collect()
}
fn put32(bytes: &mut [u8], at: usize, value: usize) {
    bytes[at..at + 4].copy_from_slice(&(value as u32).to_be_bytes());
}
fn outline_fault_font(color: bool) -> Vec<u8> {
    let original = crate::text::bundled::MONO_REGULAR_BYTES;
    let face = Face::new(Font::from_shared(Arc::from(original)).unwrap(), &[]).unwrap();
    let a = face.glyph_index('A').unwrap().0;
    let b = face.glyph_index('B').unwrap().0;
    let m = face.glyph_index('M').unwrap().0;
    let count = u16::from_be_bytes(original[4..6].try_into().unwrap()) as usize;
    let mut tables = std::collections::BTreeMap::new();
    for index in 0..count {
        let at = 12 + index * 16;
        let tag: [u8; 4] = original[at..at + 4].try_into().unwrap();
        let offset = u32::from_be_bytes(original[at + 8..at + 12].try_into().unwrap()) as usize;
        let length = u32::from_be_bytes(original[at + 12..at + 16].try_into().unwrap()) as usize;
        tables.insert(tag, original[offset..offset + length].to_vec());
    }
    let head = tables.get(b"head").unwrap();
    let long = i16::from_be_bytes(head[50..52].try_into().unwrap()) == 1;
    let glyph_count = u16::from_be_bytes(tables[b"maxp"][4..6].try_into().unwrap()) as usize;
    let old_loca = &tables[b"loca"];
    let offset = |index: usize| {
        if long {
            u32::from_be_bytes(old_loca[index * 4..index * 4 + 4].try_into().unwrap()) as usize
        } else {
            usize::from(u16::from_be_bytes(old_loca[index * 2..index * 2 + 2].try_into().unwrap())) * 2
        }
    };
    let old_glyf = &tables[b"glyf"];
    let mut loca = Vec::new();
    let mut glyf = Vec::new();
    for index in 0..glyph_count {
        loca.extend((glyf.len() as u32).to_be_bytes());
        if index == usize::from(a) {
            // Real bounded composite decode failure: A refers to itself.
            // The sfnt, cmap, metrics, directory and all other glyphs remain.
            glyf.extend(words(&[0xffff, 0, 0, 400, 700, 3, a, 10, 0]));
        } else {
            glyf.extend_from_slice(&old_glyf[offset(index)..offset(index + 1)]);
        }
        while !glyf.len().is_multiple_of(4) {
            glyf.push(0);
        }
    }
    loca.extend((glyf.len() as u32).to_be_bytes());
    tables.get_mut(b"head").unwrap()[50..52].copy_from_slice(&1_i16.to_be_bytes());
    tables.insert(*b"loca", loca);
    tables.insert(*b"glyf", glyf);
    if color {
        // Valid base M; only its second actual COLR layer fails decoding.
        tables.insert(*b"COLR", words(&[0, 1, 0, 14, 0, 20, 2, m, 0, 2, b, 0, a, 0xffff]));
        let mut cpal = words(&[0, 1, 1, 1, 0, 14, 0]);
        cpal.extend([40, 70, 210, 255]);
        tables.insert(*b"CPAL", cpal);
    }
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

fn actual_outline_fault_case(color: bool, kind: u8) {
    let font_bytes = outline_fault_font(color);
    let face = Face::new(Font::from_shared(Arc::from(font_bytes.as_slice())).unwrap(), &[]).unwrap();
    let bad = if color { "BM" } else { "BA" };
    // Both load and ordinary hmtx/GSUB/GPOS shaping are accepted. This
    // witness reaches the actual glyf/COLR draw decoder, not a marker error.
    let shaped = shape(&face, 1000.0, bad, &ShapeOptions::default());
    assert!(shaped.error.is_none());
    assert_eq!(shaped.glyphs.len(), 2);
    assert!(shaped.advance > 0.0);
    let bad_glyph = face.glyph_index(if color { 'M' } else { 'A' }).unwrap();
    if color {
        assert!(face.color_layers(bad_glyph).is_err());
    } else {
        assert!(face.outline(bad_glyph).is_err());
    }
    let valid = face.outline(face.glyph_index('B').unwrap()).unwrap();
    let text_source = match kind {
        0 => "  content.text.value: $words\n  content.text.font: faulty\n".to_owned(),
        1 => "  content.text.value: $words\n  content.text.runs: [{ start: 0, end: $bad ? 2 : 1, font: faulty }]\n".to_owned(),
        _ => "  content.canvas: [{ kind: label, x: 0, y: 0, label: $words, font: faulty, size: 30 }, { kind: label, x: 60, y: 45, label: \"B\", font: faulty, size: 18 }]\n".to_owned(),
    };
    let page = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size: 200\n  appearance.fill.color: #00FF00\n  state.local: {{ $bad = false }}\n  state.derived: {{ $words = $bad ? \"{bad}\" : \"B\", $metrics = self.content.text.metrics }}\n  interaction.pointer.click: toggle $bad\n{text_source}\n  thing valid\n    geometry.position.x: 120\n    geometry.position.y: 100\n    geometry.size: 40\n    content.text.value: \"OK\"\n    content.text.font: mono\n"
    );
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: b"desen 1\n\npackage test/outline-fault\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n".to_vec() },
        Entry { path: "pages/app.dsn".into(), bytes: page.into_bytes() },
        Entry { path: "assets/fonts/faulty/400.ttf".into(), bytes: font_bytes },
    ]).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("actual load reply")
    };
    assert!(loaded.ok, "the real font/package must load: {:?}", loaded.diagnostics);
    engine.send(launch(2.0, 300.0, 240.0));
    let good = tick(&mut engine, 3.0);
    assert!(good.diagnostics.is_empty(), "{:?}", good.diagnostics);
    assert!(
        good.frame
            .as_ref()
            .unwrap()
            .resources
            .add
            .iter()
            .any(|resource| matches!(resource, Resource::Glyph(glyph) if glyph.commands == valid))
    );
    let texts = |out: &TickOutput| {
        frame_parts(out)
            .iter()
            .filter(|part| matches!(part, PartKind::Text(text) if !text.glyphs.is_empty()))
            .count()
    };
    assert_eq!(texts(&good), if kind == 2 { 3 } else { 2 });
    let good_metrics = (kind != 2).then(|| {
        let metrics = engine.state("screens/app.dsn#app", "metrics").expect("actual native metrics readout");
        let crate::value::Value::Record(values) = &metrics else { panic!("metrics record") };
        assert!(matches!(values.get("lines"), Some(crate::value::Value::Number(n)) if *n > 0.0));
        assert!(matches!(values.get("width"), Some(crate::value::Value::Number(n)) if *n > 0.0));
        metrics
    });
    click(&mut engine, 4.0, 10, 20.0, 20.0);
    let failed = tick(&mut engine, 5.0);
    assert!(
        failed.diagnostics.iter().any(|diagnostic| diagnostic.code == "R7215"),
        "actual outline/COLR decoding failure must reach the native text owner: {:?}",
        failed.diagnostics
    );
    assert!(failed.frame.is_some(), "other real content keeps painting");
    assert_eq!(
        texts(&failed),
        if kind == 2 { 2 } else { 1 },
        "no stale B, partial prefix B or fake fallback escapes the failed paragraph/label"
    );
    assert!(frame_parts(&failed).iter().any(|part| matches!(part, PartKind::Rect(rect) if rect.fill == Some(desen_frame::Paint::Solid(Rgba8::new(0,255,0,255))))));
    assert_eq!(engine.state("screens/app.dsn#app", "bad"), Some(crate::value::Value::Boolean(true)));
    assert_eq!(engine.state("screens/app.dsn#app", "words"), Some(crate::value::Value::text(bad)));
    if kind != 2 {
        let metrics = engine.state("screens/app.dsn#app", "metrics").expect("actual failed native metrics");
        let crate::value::Value::Record(values) = metrics else { panic!("metrics record") };
        assert_eq!(values.len(), 4);
        for name in ["lines", "width", "height", "baseline"] {
            assert_eq!(
                values.get(name),
                Some(&crate::value::Value::Number(0.0)),
                "failed native {name} must not retain stale successful metrics"
            );
        }
    }
    click(&mut engine, 6.0, 20, 20.0, 20.0);
    let recovered = tick(&mut engine, 7.0);
    assert!(recovered.diagnostics.is_empty(), "{:?}", recovered.diagnostics);
    assert_eq!(texts(&recovered), if kind == 2 { 3 } else { 2 });
    if let Some(metrics) = good_metrics {
        assert_eq!(
            engine.state("screens/app.dsn#app", "metrics"),
            Some(metrics),
            "the same real text source recovers its native metrics"
        );
    }
}

fn actual_hidden_outline_suffix(color: bool, ellipsis: bool) {
    let font_bytes = outline_fault_font(color);
    let face = Face::new(Font::from_shared(Arc::from(font_bytes.as_slice())).unwrap(), &[]).unwrap();
    let bad = if color { 'M' } else { 'A' };
    let words = if ellipsis { format!("{}{bad}", "B".repeat(40)) } else { format!("B\n{bad}") };
    let height = if ellipsis { 100.0 } else { face.line_metrics(20.0).height() };
    let overflow = if ellipsis { "ellipsis" } else { "clip" };
    let page = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: {height}\n  state.local: {{ $words: text = {words:?} }}\n  state.derived: {{ $metrics = self.content.text.metrics }}\n  content.text.value: $words\n  content.text.font: faulty\n  content.text.size: 20\n  content.text.wrapping: off\n  content.text.overflow: {overflow}\n"
    );
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: b"desen 1\n\npackage test/hidden-outline\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n".to_vec() },
        Entry { path: "pages/app.dsn".into(), bytes: page.into_bytes() },
        Entry { path: "assets/fonts/faulty/400.ttf".into(), bytes: font_bytes },
    ]).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("actual load reply")
    };
    assert!(loaded.ok, "{:?}", loaded.diagnostics);
    engine.send(launch(2.0, 300.0, 240.0));
    let out = tick(&mut engine, 3.0);
    assert!(
        out.diagnostics.is_empty(),
        "a glyph excluded by the actual final box is not an outline consumer: {:?}",
        out.diagnostics
    );
    let frame = out.frame.as_ref().expect("valid selected native projection must paint");
    assert!(
        frame_parts(&out).iter().any(|part| matches!(part, PartKind::Text(text) if !text.glyphs.is_empty()))
    );
    assert!(
        frame
            .resources
            .add
            .iter()
            .filter_map(|resource| match resource {
                Resource::Glyph(glyph) => Some(glyph),
                _ => None,
            })
            .all(|glyph| !glyph.commands.is_empty() || glyph.color_layers.is_some()),
        "hidden faulty suffix must not emit a blank glyph resource"
    );
    assert_eq!(engine.state("screens/app.dsn#app", "words"), Some(crate::value::Value::text(&words)));
    let metrics = engine.state("screens/app.dsn#app", "metrics").expect("actual constrained metrics");
    let crate::value::Value::Record(values) = metrics else { panic!("metrics record") };
    assert_eq!(values.get("lines"), Some(&crate::value::Value::Number(1.0)));
    assert!(matches!(values.get("width"), Some(crate::value::Value::Number(n)) if *n > 0.0));
}

#[test]
fn actual_glyf_outline_fault_is_local_to_consumed_native_text_and_recovers() {
    for kind in 0..3 {
        actual_outline_fault_case(false, kind);
    }
    actual_hidden_outline_suffix(false, true);
    actual_hidden_outline_suffix(false, false);
}
#[test]
fn actual_colr_layer_fault_is_atomic_for_consumed_native_text_and_recovers() {
    for kind in 0..3 {
        actual_outline_fault_case(true, kind);
    }
    actual_hidden_outline_suffix(true, true);
    actual_hidden_outline_suffix(true, false);
}
