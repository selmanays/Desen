//! Measures the renderer on a 1280×800 frame with about 300 rects and 2000
//! glyphs:
//!
//! ```text
//! cargo run --release -p desen-render-cpu --example throughput
//! ```

#![allow(clippy::print_stdout)]

use desen_frame::*;
use desen_render_cpu::Renderer;
use std::time::{Duration, Instant};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
const GLYPH_KINDS: u64 = 48;

/// A small fixed-seed generator so every run draws the same frame.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * (self.next() % 10_000) as f32 / 10_000.0
    }
}

fn p(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// Glyph-like outlines: rings, arches and blobs of varying widths, each
/// with lines, quadratic and cubic segments.
fn glyph(id: u64) -> GlyphResource {
    let w = 0.4 + 0.02 * (id / 3) as f32;
    let x = |f: f32| 0.05 + f * w;
    let commands = match id % 3 {
        0 => vec![
            Command::Move(p(x(0.0), -0.7)),
            Command::Line(p(x(1.0), -0.7)),
            Command::Line(p(x(1.0), 0.0)),
            Command::Line(p(x(0.0), 0.0)),
            Command::Close,
            Command::Move(p(x(0.2), -0.6)),
            Command::Line(p(x(0.2), -0.1)),
            Command::Quad(p(x(0.5), -0.3), p(x(0.8), -0.1)),
            Command::Cubic(p(x(0.9), -0.3), p(x(0.7), -0.4), p(x(0.8), -0.6)),
            Command::Close,
        ],
        1 => vec![
            Command::Move(p(x(0.0), 0.0)),
            Command::Quad(p(x(0.5), -1.1), p(x(1.0), 0.0)),
            Command::Line(p(x(0.75), 0.0)),
            Command::Quad(p(x(0.5), -0.6), p(x(0.25), 0.0)),
            Command::Close,
        ],
        _ => {
            let (cx, cy, rx, ry) = (x(0.5), -0.35, 0.5 * w, 0.35);
            let (kx, ky) = (0.552_284_8 * rx, 0.552_284_8 * ry);
            vec![
                Command::Move(p(cx, cy - ry)),
                Command::Cubic(p(cx + kx, cy - ry), p(cx + rx, cy - ky), p(cx + rx, cy)),
                Command::Cubic(p(cx + rx, cy + ky), p(cx + kx, cy + ry), p(cx, cy + ry)),
                Command::Cubic(p(cx - kx, cy + ry), p(cx - rx, cy + ky), p(cx - rx, cy)),
                Command::Cubic(p(cx - rx, cy - ky), p(cx - kx, cy - ry), p(cx, cy - ry)),
                Command::Close,
            ]
        }
    };
    GlyphResource { id, commands, color_layers: None }
}

fn scene() -> Frame {
    let mut rng = Lcg(7);
    let mut parts = vec![Part {
        id: 1,
        kind: PartKind::Rect(RectPart {
            bounds: Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
            radii: NO_RADII,
            fill: Some(Paint::Solid(Rgba8::new(250, 250, 248, 255))),
            borders: Borders::none(),
            shadows: Vec::new(),
        }),
    }];
    for i in 0..300u64 {
        let w = rng.range(30.0, 220.0).round();
        let h = rng.range(16.0, 90.0).round();
        let x = rng.range(0.0, WIDTH as f32 - w).round();
        let y = rng.range(0.0, HEIGHT as f32 - h).round();
        let c = rng.next();
        let fill = Rgba8::new(c as u8, (c >> 8) as u8, (c >> 16) as u8, if i % 4 == 0 { 200 } else { 255 });
        let radius = if i % 3 == 0 { 0.0 } else { 6.0 };
        let borders = if i % 3 == 2 {
            Borders::uniform(Border {
                width: 1.0,
                paint: Paint::Solid(Rgba8::new(40, 40, 40, 255)),
                style: BorderStyle::Solid,
            })
        } else {
            Borders::none()
        };
        parts.push(Part {
            id: 10 + i,
            kind: PartKind::Rect(RectPart {
                bounds: Rect::new(x, y, w, h),
                radii: [p(radius, radius); 4],
                fill: Some(Paint::Solid(fill)),
                borders,
                shadows: Vec::new(),
            }),
        });
    }
    // 40 lines of 50 glyphs at 14 px, whole-pixel baselines (the core snaps
    // them) and fractional advances.
    for line in 0..40u64 {
        let baseline = 20.0 + line as f32 * 19.0;
        let glyphs = (0..50)
            .map(|i| PositionedGlyph {
                glyph: 1000 + u64::from(rng.next()) % GLYPH_KINDS,
                x: 16.0 + i as f32 * 8.37,
                y: baseline,
            })
            .collect();
        parts.push(Part {
            id: 2000 + line,
            kind: PartKind::Text(TextPart {
                glyphs,
                size: 14.0,
                paint: Paint::Solid(Rgba8::new(20, 20, 20, 255)),
                stroke: None,
            }),
        });
    }
    let mut root = Layer::plain(1);
    root.parts = parts;
    Frame {
        size: Size { width: WIDTH, height: HEIGHT },
        root,
        resources: Resources {
            add: (0..GLYPH_KINDS).map(|i| Resource::Glyph(glyph(1000 + i))).collect(),
            remove: Vec::new(),
        },
        damage: Vec::new(),
    }
}

fn time(runs: u32, mut f: impl FnMut()) -> Duration {
    let start = Instant::now();
    for _ in 0..runs {
        f();
    }
    start.elapsed() / runs
}

fn main() {
    let frame = scene();
    let mut renderer = Renderer::new();
    let mut pixels = vec![0u8; WIDTH as usize * HEIGHT as usize * 4];

    let cold = time(1, || {
        let _ = renderer.render(&frame, &mut pixels);
    });

    let mut warm_frame = frame.clone();
    warm_frame.resources.add.clear();
    let runs = 50;
    let full = time(runs, || {
        renderer.invalidate();
        let _ = renderer.render(&warm_frame, &mut pixels);
    });

    let mut damaged = warm_frame.clone();
    damaged.damage = vec![Rect::new(300.0, 200.0, 240.0, 60.0)];
    let partial = time(runs, || {
        let _ = renderer.render(&damaged, &mut pixels);
    });

    let mut rects_only = warm_frame.clone();
    rects_only.root.parts.retain(|part| matches!(part.kind, PartKind::Rect(_)));
    let rects_time = time(runs, || {
        renderer.invalidate();
        let _ = renderer.render(&rects_only, &mut pixels);
    });
    let mut text_only = warm_frame.clone();
    text_only.root.parts.retain(|part| matches!(part.kind, PartKind::Text(_)));
    let text_time = time(runs, || {
        renderer.invalidate();
        let _ = renderer.render(&text_only, &mut pixels);
    });
    // Text moving by a fraction of a pixel every frame: glyphs are drawn at
    // their exact positions, so new origins are rasterized again.
    let moving: Vec<Frame> = (1..=runs)
        .map(|k| {
            let mut moved = text_only.clone();
            for part in &mut moved.root.parts {
                if let PartKind::Text(t) = &mut part.kind {
                    for g in &mut t.glyphs {
                        g.x += k as f32 * 0.37;
                    }
                }
            }
            moved
        })
        .collect();
    let mut next = moving.iter();
    let moving_time = time(runs, || {
        if let Some(moved) = next.next() {
            renderer.invalidate();
            let _ = renderer.render(moved, &mut pixels);
        }
    });

    let glyphs: usize = frame
        .root
        .parts
        .iter()
        .map(|part| match &part.kind {
            PartKind::Text(t) => t.glyphs.len(),
            _ => 0,
        })
        .sum();
    let rects = frame.root.parts.iter().filter(|part| matches!(part.kind, PartKind::Rect(_))).count();
    let mpx = f64::from(WIDTH * HEIGHT) / 1e6;
    println!("{WIDTH}×{HEIGHT}, {rects} rects, {glyphs} glyphs");
    println!("first frame (cold glyph cache): {:.2} ms", cold.as_secs_f64() * 1e3);
    println!(
        "full repaint (warm cache):      {:.2} ms, {:.0} Mpx/s",
        full.as_secs_f64() * 1e3,
        mpx / full.as_secs_f64()
    );
    println!("  of which rects:               {:.2} ms", rects_time.as_secs_f64() * 1e3);
    println!("  of which text (clear + glyphs): {:.2} ms", text_time.as_secs_f64() * 1e3);
    println!("  text moving by 0.37 px a frame: {:.2} ms", moving_time.as_secs_f64() * 1e3);
    println!("240×60 damage repaint:          {:.3} ms", partial.as_secs_f64() * 1e3);
}
