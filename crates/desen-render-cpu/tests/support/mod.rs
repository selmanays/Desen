//! Frame builders and reference-image checks shared by the pixel tests.

#![allow(dead_code)]

pub mod png;
pub mod scene;

use desen_frame::*;
use desen_render_cpu::{RenderReport, Renderer};
use std::path::PathBuf;

pub const WHITE: Rgba8 = Rgba8::new(255, 255, 255, 255);
pub const BLACK: Rgba8 = Rgba8::new(0, 0, 0, 255);
pub const RED: Rgba8 = Rgba8::new(255, 0, 0, 255);
pub const GREEN: Rgba8 = Rgba8::new(0, 255, 0, 255);
pub const BLUE: Rgba8 = Rgba8::new(0, 0, 255, 255);

pub fn p(x: f32, y: f32) -> Point {
    Point { x, y }
}

pub fn rect_part(id: u64, bounds: Rect, fill: Rgba8) -> Part {
    Part {
        id,
        kind: PartKind::Rect(RectPart {
            bounds,
            radii: NO_RADII,
            fill: Some(Paint::Solid(fill)),
            borders: Borders::none(),
            shadows: Vec::new(),
        }),
    }
}

pub fn rounded_part(id: u64, bounds: Rect, radii: Radii, fill: Option<Paint>, borders: Borders) -> Part {
    Part { id, kind: PartKind::Rect(RectPart { bounds, radii, fill, borders, shadows: Vec::new() }) }
}

pub fn solid_border(width: f32, color: Rgba8) -> Border {
    Border { width, paint: Paint::Solid(color), style: BorderStyle::Solid }
}

pub fn path_part(id: u64, commands: Vec<Command>, rule: FillRule, fill: Rgba8) -> Part {
    Part {
        id,
        kind: PartKind::Path(PathPart {
            commands,
            fill_rule: rule,
            fill: Some(Paint::Solid(fill)),
            stroke: None,
        }),
    }
}

pub fn layer_part(id: u64, layer: Layer) -> Part {
    Part { id, kind: PartKind::Layer(Box::new(layer)) }
}

pub fn text_part(id: u64, glyphs: &[(u64, f32, f32)], size: f32, color: Rgba8) -> Part {
    Part {
        id,
        kind: PartKind::Text(TextPart {
            glyphs: glyphs.iter().map(|&(glyph, x, y)| PositionedGlyph { glyph, x, y }).collect(),
            size,
            paint: Paint::Solid(color),
            stroke: None,
        }),
    }
}

pub fn polygon(points: &[(f32, f32)]) -> Vec<Command> {
    let mut commands = Vec::new();
    for (i, &(x, y)) in points.iter().enumerate() {
        commands.push(if i == 0 { Command::Move(p(x, y)) } else { Command::Line(p(x, y)) });
    }
    commands.push(Command::Close);
    commands
}

/// A five-pointed star drawn in one stroke, so its centre winds twice.
pub fn star(cx: f32, cy: f32, r: f32) -> Vec<Command> {
    // Unit-circle points at 90° + k·144°, precomputed so the test does not
    // depend on the platform's trigonometry.
    const PTS: [(f32, f32); 5] = [
        (0.0, -1.0),
        (0.587_785_25, 0.809_017),
        (-0.951_056_5, -0.309_017),
        (0.951_056_5, -0.309_017),
        (-0.587_785_25, 0.809_017),
    ];
    polygon(&PTS.map(|(x, y)| (cx + x * r, cy + y * r)))
}

/// A synthetic glyph: an "O"-like square ring with a curved notch, in em
/// units with y down and the baseline at 0.
pub fn ring_glyph(id: u64) -> GlyphResource {
    let mut commands = polygon(&[(0.1, -0.7), (0.6, -0.7), (0.6, 0.0), (0.1, 0.0)]);
    commands.extend([
        Command::Move(p(0.2, -0.6)),
        Command::Line(p(0.2, -0.1)),
        Command::Quad(p(0.35, -0.3), p(0.5, -0.1)),
        Command::Cubic(p(0.55, -0.3), p(0.45, -0.4), p(0.5, -0.6)),
        Command::Close,
    ]);
    GlyphResource { id, commands, color_layers: None }
}

pub fn frame(width: u32, height: u32, parts: Vec<Part>) -> Frame {
    let mut root = Layer::plain(1);
    root.parts = parts;
    Frame { size: Size { width, height }, root, resources: Resources::default(), damage: Vec::new() }
}

pub fn render(frame: &Frame) -> (Vec<u8>, RenderReport) {
    let mut renderer = Renderer::new();
    let mut pixels = vec![0u8; frame.size.width as usize * frame.size.height as usize * 4];
    let report = renderer.render(frame, &mut pixels).unwrap();
    (pixels, report)
}

pub fn px(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
}

fn out_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("render-cpu");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes the image under `target/` and compares it with the committed
/// reference `tests/reference/<name>.png`. `DESEN_UPDATE_REFERENCES=1`
/// rewrites the reference instead.
pub fn check_reference(name: &str, width: u32, height: u32, pixels: &[u8]) {
    let bytes = png::encode(width, height, pixels);
    let actual = out_dir().join(format!("{name}.png"));
    std::fs::write(&actual, &bytes).unwrap();
    let reference =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/reference").join(format!("{name}.png"));
    if std::env::var_os("DESEN_UPDATE_REFERENCES").is_some() {
        std::fs::write(&reference, &bytes).unwrap();
        return;
    }
    let expected = std::fs::read(&reference).unwrap_or_else(|_| {
        panic!("missing reference {}; run with DESEN_UPDATE_REFERENCES=1", reference.display())
    });
    let expected = png::decode(&expected).unwrap();
    assert_eq!((expected.width, expected.height), (width, height), "{name}: size");
    if expected.pixels != pixels {
        let diffs = expected.pixels.chunks(4).zip(pixels.chunks(4)).filter(|(a, b)| a != b).count();
        let first = expected.pixels.chunks(4).zip(pixels.chunks(4)).position(|(a, b)| a != b).unwrap_or(0);
        panic!(
            "{name}: {diffs} pixels differ from the reference; first at ({}, {}); actual image at {}",
            first as u32 % width,
            first as u32 / width,
            actual.display()
        );
    }
}
