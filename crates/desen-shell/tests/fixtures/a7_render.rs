//! Authored A7 acceptance data, shared by native CPU/Metal and public WebShell.
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::text::{BundledFamily, Face, Font, FontRegistry};
use desen_frame::*;

pub const WIDTH: u32 = 360;
pub const HEIGHT: u32 = 220;
pub const MANIFEST: &str =
    "desen 1\n\npackage test/a7-render\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
pub const SOURCE: &str = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 360
  geometry.size.height: 220
  layout.flow: free
  appearance.fill.color: #FFFFFF
  state.local: { $bold = false, $shown = true }
  interaction.keyboard.key("b"): toggle $bold
  interaction.keyboard.key("x"): set $shown = false

  thing primary
    geometry.position.x: 8
    geometry.position.y: 8
    geometry.size.width: 240
    geometry.size.height: 36
    content.text.value: "AVATAR q́"
    content.text.size: 24

  thing coverage
    geometry.position.x: 8
    geometry.position.y: 48
    geometry.size.width: 240
    geometry.size.height: 40
    content.text.value: "Ϣ⇴"
    content.text.size: 28

  thing weighted
    geometry.position.x: 8
    geometry.position.y: 94
    geometry.size.width: 240
    geometry.size.height: 40
    content.text.value: "M"
    content.text.font: mono
    content.text.size: 28
    content.text.weight: $bold ? 700 : 400

  thing colored
    existence.mounted: $shown
    geometry.position.x: 262
    geometry.position.y: 8
    geometry.size.width: 90
    geometry.size.height: 86
    content.text.value: "🫩☺️"
    content.text.size: 35
    content.text.fill: #00FF00
    content.text.stroke.width: 5
    content.text.stroke.color: #FF0000

  thing labeled
    geometry.position.x: 8
    geometry.position.y: 150
    geometry.size.width: 240
    geometry.size.height: 52
    content.canvas: [{ kind: label, x: 0, y: 0, label: "L", font: editorial, size: 30, weight: 400, fill: #223344 }]

  thing tiled
    geometry.position.x: 264
    geometry.position.y: 116
    geometry.size.width: 84
    geometry.size.height: 72
    appearance.fill.image: pattern
    appearance.fill.image.fit: tile
    appearance.fill.image.alignment: top-start
"#;
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0, 1, 8, 6, 0, 0, 0, 27,
    224, 20, 180, 0, 0, 0, 18, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 12, 25, 254, 255, 7, 0,
    35, 233, 5, 251, 112, 149, 157, 98, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

pub fn archive() -> Result<Vec<u8>, String> {
    Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "pages/app.dsn".into(), bytes: SOURCE.as_bytes().to_vec() },
        Entry {
            path: "assets/fonts/editorial/400.ttf".into(),
            bytes: desen_core::text::bundled::MONO_REGULAR_BYTES.to_vec(),
        },
        Entry { path: "assets/images/pattern.png".into(), bytes: PNG.to_vec() },
    ])
    .map(|a| a.to_bytes())
    .map_err(|e| e.to_string())
}

pub fn launch(t: f64) -> Message {
    let mut environment = default_environment();
    environment.viewport.width = f64::from(WIDTH);
    environment.viewport.height = f64::from(HEIGHT);
    environment.density = 1.0;
    Message {
        t,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    }
}

pub fn key(t: f64, value: &str) -> Message {
    Message {
        t,
        body: MessageBody::Input(Input {
            id: t as u64,
            kind: InputKind::Key(KeyInput {
                kind: KeyPhase::Down,
                key: value.into(),
                physical: format!("Key{}", value.to_uppercase()),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }),
        }),
    }
}

fn glyph_ids(layer: &Layer, out: &mut Vec<u64>) {
    for part in &layer.parts {
        match &part.kind {
            PartKind::Text(text) => out.extend(text.glyphs.iter().map(|g| g.glyph)),
            PartKind::Layer(child) => glyph_ids(child, out),
            _ => {}
        }
    }
}

fn referenced_outline(frame: &Frame, commands: &[Command]) -> bool {
    let mut ids = Vec::new();
    glyph_ids(&frame.root, &mut ids);
    frame
        .resources
        .add
        .iter()
        .any(|r| matches!(r,Resource::Glyph(g) if ids.contains(&g.id) && g.commands == commands))
}

pub fn validate_initial(frame: &Frame) -> Result<(), String> {
    if frame.size != (Size { width: WIDTH, height: HEIGHT }) {
        return Err("authored frame dimensions differ".into());
    }
    let registry = FontRegistry::bundled().map_err(|e| e.to_string())?;
    let primary = registry
        .select(BundledFamily::Sans, 400.0, false)
        .and_then(|id| registry.face(id))
        .ok_or("Sans primary absent")?;
    let primary_glyph = primary.glyph_index('A').ok_or("actual Google primary glyph absent")?;
    if !referenced_outline(frame, &primary.outline(primary_glyph).map_err(|e| e.to_string())?) {
        return Err("actual Google primary glyph not referenced".into());
    }
    for ch in ['Ϣ', '⇴'] {
        if primary.glyph_index(ch).is_some() {
            return Err(format!("{ch} does not exercise fallback"));
        }
        let face = registry
            .faces()
            .iter()
            .find(|e| {
                e.family == BundledFamily::Sans
                    && e.style == desen_core::text::bundled::Style::Upright
                    && e.face.glyph_index(ch).is_some()
            })
            .map(|e| &e.face)
            .ok_or_else(|| format!("required actual coverage absent for {ch}"))?;
        let glyph =
            face.glyph_index(ch).ok_or_else(|| format!("required actual coverage glyph absent for {ch}"))?;
        let outline = face.outline(glyph).map_err(|e| e.to_string())?;
        if !referenced_outline(frame, &outline) {
            return Err(format!("actual authored glyph {ch} not referenced by Frame"));
        }
    }
    let label = Face::new(
        Font::from_static(desen_core::text::bundled::MONO_REGULAR_BYTES).map_err(|e| e.to_string())?,
        &[],
    )
    .map_err(|e| e.to_string())?;
    let glyph = label.glyph_index('L').ok_or("package label glyph absent")?;
    if !referenced_outline(frame, &label.outline(glyph).map_err(|e| e.to_string())?) {
        return Err("actual package Canvas glyph absent".into());
    }
    let mut ids = Vec::new();
    glyph_ids(&frame.root, &mut ids);
    let colors = frame.resources.add.iter().filter(|r| matches!(r, Resource::Glyph(g) if ids.contains(&g.id) && g.color_layers.as_ref().is_some_and(|layers| layers.iter().any(|l| !l.commands.is_empty())))).count();
    if colors != 2 {
        return Err(format!("two actual Unicode16/VS16 COLR drawings required, got {colors}"));
    }
    let image = frame
        .resources
        .add
        .iter()
        .find_map(|r| match r {
            Resource::Image(i)
                if i.width == 3
                    && i.height == 1
                    && i.pixels == [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255] =>
            {
                Some(i)
            }
            _ => None,
        })
        .ok_or("actual PNG decode absent")?;
    fn images(layer: &Layer, out: &mut Vec<ImagePart>) {
        for part in &layer.parts {
            match &part.kind {
                PartKind::Image(image) => out.push(*image),
                PartKind::Layer(child) => images(child, out),
                _ => {}
            }
        }
    }
    let mut parts = Vec::new();
    images(&frame.root, &mut parts);
    if parts.len() != 1
        || parts[0].image != image.id
        || parts[0].addressing != ImageAddress::Repeat
        || parts[0].source.width != 84.0
        || parts[0].source.height != 72.0
        || parts[0].dest.width != 84.0
        || parts[0].dest.height != 72.0
    {
        return Err(format!("actual authored repeat ImagePart link/extents differ: {parts:?}"));
    }
    Ok(())
}

pub fn frames() -> Result<Vec<Frame>, String> {
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load { archive: archive()?, hash: None, bindings: None }),
    }) else {
        return Err("Load result absent".into());
    };
    if !loaded.ok || !loaded.diagnostics.is_empty() {
        return Err(format!("authored load: {:?}", loaded.diagnostics));
    }
    engine.send(launch(2.0));
    let mut frames = Vec::new();
    for (time, change) in [(3.0, None), (5.0, Some("b")), (7.0, Some("x"))] {
        if let Some(key_name) = change {
            engine.send(key(time - 1.0, key_name));
        }
        let Reply::Tick(output) = engine.send(Message { t: time, body: MessageBody::Tick }) else {
            return Err("Tick result absent".into());
        };
        if !output.diagnostics.is_empty() {
            return Err(format!("authored diagnostics: {:?}", output.diagnostics));
        }
        frames.push(output.frame.ok_or("actual changed Frame absent")?);
    }
    validate_initial(&frames[0])?;
    let registry = FontRegistry::bundled().map_err(|e| e.to_string())?;
    let id = registry.select(BundledFamily::Mono, 700.0, false).ok_or("Mono700 absent")?;
    let entry = registry.entry(id).ok_or("Mono700 metadata absent")?;
    if entry.weight != 700 {
        return Err("real Mono700 weight absent".into());
    }
    let glyph = entry.face.glyph_index('M').ok_or("Mono700 M absent")?;
    if !referenced_outline(&frames[1], &entry.face.outline(glyph).map_err(|e| e.to_string())?) {
        return Err("keyboard change did not emit the actual bold glyph".into());
    }
    Ok(frames)
}
