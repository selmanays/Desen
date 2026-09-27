//! Paragraphs through the paint path: laid-out text, selection and caret
//! into a `PaintTree`, `FrameBuilder` with the registry as its glyph
//! source, and the Frame rasterized to `target/text-tests/paragraphs.png`
//! for looking at.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use desen_frame::{Command, Frame, Layer, PartKind, Resource, Rgba8, Size};

use super::*;
use crate::layout::Length;
use crate::paint::{FrameBuilder, Highlight, Node, Paint, PaintTree, Text, TextRun, Window};
use crate::text::bundled::BundledFamily;
use crate::text::input::InputGeometry;
use crate::text::tests::raster::Canvas;

fn fonts() -> &'static FontRegistry {
    static FONTS: OnceLock<FontRegistry> = OnceLock::new();
    FONTS.get_or_init(|| FontRegistry::bundled().unwrap())
}

const INK: Rgba8 = Rgba8::new(30, 30, 30, 255);
const SELECTION: Rgba8 = Rgba8::new(13, 153, 255, 64);

struct Sample {
    text: &'static str,
    style: TextStyle,
    kind: ParagraphKind,
    width: f64,
    height: Option<f64>,
    /// A selection and the caret at its end; an input also scrolls to it.
    selection: Option<(usize, usize)>,
}

fn sample(text: &'static str, style: TextStyle, width: f64) -> Sample {
    Sample { text, style, kind: ParagraphKind::Text, width, height: None, selection: None }
}

fn samples() -> Vec<Sample> {
    let sans = |size: f64| TextStyle { size, ..TextStyle::default() };
    let mono = |size: f64| TextStyle { family: BundledFamily::Mono, ..sans(size) };
    let long = "Şırnak'ın İğdır'daki çiçekleri ılık öğleden sonra açtı; the quick brown fox \
                jumps over the lazy dog and keeps running.";
    vec![
        sample("Pages", TextStyle { weight: 600.0, ..sans(11.0) }, 360.0),
        sample("appearance.fill.color", TextStyle { size: 11.0, ..sans(11.0) }, 360.0),
        Sample {
            kind: ParagraphKind::LineInput,
            height: Some(16.0),
            selection: Some((34, 45)),
            ..sample("{ $count: number = 0, $label: text = \"Hello\" }", mono(12.0), 220.0)
        },
        sample(long, TextStyle { alignment: TextAlign::Justify, ..sans(14.0) }, 360.0),
        sample("centered\nlines of text", TextStyle { alignment: TextAlign::Center, ..sans(14.0) }, 360.0),
        sample("end-aligned", TextStyle { alignment: TextAlign::End, ..sans(14.0) }, 360.0),
        Sample {
            kind: ParagraphKind::MultilineInput,
            selection: Some((10, 70)),
            ..sample(long, sans(13.0), 250.0)
        },
        sample(
            "A single line that is much too long for its box",
            TextStyle { wrapping: Wrapping::Off, overflow: Overflow::Ellipsis, ..sans(14.0) },
            250.0,
        ),
        sample(long, TextStyle { max_lines: Some(2), overflow: Overflow::Ellipsis, ..sans(14.0) }, 300.0),
        sample(
            "documents/2026/september/report-final-v3.pdf",
            TextStyle { wrapping: Wrapping::Off, overflow: Overflow::MiddleEllipsis, ..sans(14.0) },
            250.0,
        ),
        sample("mono Ωμέγα Жизнь ไทย 42", mono(14.0), 360.0),
        sample(
            "Bold italic, tracked",
            TextStyle { weight: 700.0, italic: true, tracking: Length::percent(10.0), ..sans(16.0) },
            360.0,
        ),
        sample("Tall\nlines", TextStyle { line_height: Some(2.0), ..sans(12.0) }, 360.0),
    ]
}

/// Paints the samples one under the other, each in an outlined box.
fn paint_tree() -> (PaintTree, u32) {
    let mut tree = PaintTree::new();
    let mut y = 10.0;
    for (index, s) in samples().iter().enumerate() {
        let mut p = Paragraph::new(fonts(), s.text, &s.style, s.kind);
        p.layout(TextBox::new(Some(s.width), None));
        let height = s.height.unwrap_or_else(|| p.visible_height());
        p.layout(TextBox::new(Some(s.width), Some(height)));
        let origin = Point64::new(0.0, 0.0);
        let geometry = InputGeometry::new(&p, origin, Point64::default(), 1.5);
        let scroll = match (s.kind.is_input(), s.selection) {
            (true, Some((_, end))) => geometry.reveal(end),
            _ => Point64::default(),
        };
        let geometry = InputGeometry::new(&p, origin, scroll, 1.5);
        let text_origin = geometry.text_origin();
        let mut glyphs = Vec::new();
        let mut lines = Vec::new();
        p.write_glyphs(text_origin, &mut glyphs, &mut lines);
        let runs: Vec<TextRun<'_>> = lines
            .iter()
            .map(|l| TextRun {
                size: p.size(),
                baseline: l.baseline,
                paint: Paint::Solid(INK),
                stroke: None,
                glyphs: &glyphs[l.glyphs.clone()],
                decorations: &[],
            })
            .collect();
        let mut selection = Vec::new();
        let mut caret = None;
        if let Some((start, end)) = s.selection {
            p.selection_rects(start, end, &mut selection);
            for r in &mut selection {
                r.x += text_origin.x;
                r.y += text_origin.y;
            }
            caret = Some(Highlight { rect: geometry.caret_bounds(end, Affinity::Downstream), color: INK });
        }
        let clip = (s.kind.is_input() || p.clips()).then(|| Rect64::new(0.0, 0.0, s.width, height));
        let text = Text {
            clip,
            selection: &selection,
            selection_color: SELECTION,
            runs: &runs,
            caret,
            ..Text::default()
        };
        let node =
            Node { text: Some(text), ..Node::new(index as u64 + 1, Rect64::new(20.0, y, s.width, height)) };
        tree.push(None, node).unwrap();
        y += height + 14.0;
    }
    (tree, y as u32 + 10)
}

/// A small Frame rasterizer for this test: solid rects and glyphs, with
/// translate-and-scale transforms and rectangular clips.
struct Raster {
    canvas: Canvas,
    glyphs: BTreeMap<u64, Vec<Command>>,
}

#[derive(Clone, Copy)]
struct Place {
    scale: f32,
    dx: f32,
    dy: f32,
    clip: (f32, f32, f32, f32),
}

impl Raster {
    fn layer(&mut self, layer: &Layer, outer: Place) {
        let t = layer.transform;
        let mut place = Place {
            scale: outer.scale * t[0],
            dx: outer.dx + outer.scale * t[2],
            dy: outer.dy + outer.scale * t[5],
            clip: outer.clip,
        };
        if let Some(clip) = &layer.clip {
            let r = clip.rect;
            let (x0, y0) = (place.dx + place.scale * r.x, place.dy + place.scale * r.y);
            let (x1, y1) = (x0 + place.scale * r.width, y0 + place.scale * r.height);
            let c = place.clip;
            place.clip = (c.0.max(x0), c.1.max(y0), c.2.min(x1), c.3.min(y1));
        }
        for part in &layer.parts {
            match &part.kind {
                PartKind::Rect(rect) => {
                    if let Some(desen_frame::Paint::Solid(color)) = rect.fill {
                        let b = rect.bounds;
                        let x0 = place.dx + place.scale * b.x;
                        let y0 = place.dy + place.scale * b.y;
                        self.rect(x0, y0, place.scale * b.width, place.scale * b.height, color, place.clip);
                    }
                }
                PartKind::Text(text) => {
                    let mut scratch = Canvas::new(self.canvas.width, self.canvas.height);
                    for g in &text.glyphs {
                        if let Some(commands) = self.glyphs.get(&g.glyph) {
                            let (x, y) = (place.dx + place.scale * g.x, place.dy + place.scale * g.y);
                            scratch.fill(commands, text.size * place.scale, x, y);
                        }
                    }
                    self.composite(&scratch, place.clip);
                }
                PartKind::Layer(inner) => self.layer(inner, place),
                PartKind::Image(_) | PartKind::Path(_) => {}
            }
        }
    }

    fn inside(clip: (f32, f32, f32, f32), x: usize, y: usize) -> bool {
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        cx >= clip.0 && cx < clip.2 && cy >= clip.1 && cy < clip.3
    }

    fn composite(&mut self, scratch: &Canvas, clip: (f32, f32, f32, f32)) {
        for (i, ink) in scratch.coverage.iter().enumerate() {
            if *ink > 0.0 && Self::inside(clip, i % scratch.width, i / scratch.width) {
                let cell = &mut self.canvas.coverage[i];
                *cell = (*cell + ink).min(1.0);
            }
        }
    }

    /// A rect as grey ink: its alpha times its darkness.
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba8, clip: (f32, f32, f32, f32)) {
        let lum = (0.3 * f32::from(color.r) + 0.59 * f32::from(color.g) + 0.11 * f32::from(color.b)) / 255.0;
        let ink = f32::from(color.a) / 255.0 * (1.0 - lum).max(0.25);
        let (x0, y0) = (x.max(0.0).floor() as usize, y.max(0.0).floor() as usize);
        let (x1, y1) = ((x + w).ceil().max(0.0) as usize, (y + h).ceil().max(0.0) as usize);
        for py in y0..y1.min(self.canvas.height) {
            for px in x0..x1.min(self.canvas.width) {
                let cover_x = ((px + 1) as f32).min(x + w) - (px as f32).max(x);
                let cover_y = ((py + 1) as f32).min(y + h) - (py as f32).max(y);
                if cover_x > 0.0 && cover_y > 0.0 && Self::inside(clip, px, py) {
                    let cell = &mut self.canvas.coverage[py * self.canvas.width + px];
                    *cell = (*cell + ink * cover_x * cover_y).min(1.0);
                }
            }
        }
    }

    /// A one-pixel outline, lighter than text.
    fn outline(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let grey = Rgba8::new(0, 0, 0, 40);
        let all = (0.0, 0.0, f32::MAX, f32::MAX);
        self.rect(x - 1.0, y - 1.0, w + 2.0, 1.0, grey, all);
        self.rect(x - 1.0, y + h, w + 2.0, 1.0, grey, all);
        self.rect(x - 1.0, y, 1.0, h, grey, all);
        self.rect(x + w, y, 1.0, h, grey, all);
    }
}

fn render(frame: &Frame) -> Raster {
    let glyphs = frame
        .resources
        .add
        .iter()
        .filter_map(|r| match r {
            Resource::Glyph(g) => Some((g.id, g.commands.clone())),
            _ => None,
        })
        .collect();
    let mut raster =
        Raster { canvas: Canvas::new(frame.size.width as usize, frame.size.height as usize), glyphs };
    let place = Place { scale: 1.0, dx: 0.0, dy: 0.0, clip: (0.0, 0.0, f32::MAX, f32::MAX) };
    raster.layer(&frame.root, place);
    raster
}

#[test]
fn render_paragraphs_to_png() {
    let (tree, height) = paint_tree();
    let mut source = fonts();
    // Density 2, to look at details.
    let window = Window { size: Size { width: 800, height: height * 2 }, density: 2.0 };
    let frame = FrameBuilder::new().build(&tree, window, &mut source).unwrap();
    let glyph_resources = frame.resources.add.iter().filter(|r| matches!(r, Resource::Glyph(_))).count();
    assert!(glyph_resources > 60, "{glyph_resources} glyph outlines");
    let mut raster = render(&frame);
    let mut y = 10.0;
    for s in samples() {
        let mut p = Paragraph::new(fonts(), s.text, &s.style, s.kind);
        p.layout(TextBox::new(Some(s.width), None));
        let h = s.height.unwrap_or_else(|| p.visible_height());
        raster.outline(40.0, 2.0 * y as f32, 2.0 * s.width as f32, 2.0 * h as f32);
        y += h + 14.0;
    }
    let ink: f32 = raster.canvas.coverage.iter().sum();
    assert!(ink > 3000.0, "the samples drew ink: {ink}");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/text-tests");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("paragraphs.png"), raster.canvas.png()).unwrap();
}
