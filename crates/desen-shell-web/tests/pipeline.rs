//! The drawing pipeline without a runtime: resolved leaves → layout →
//! paint → the CPU renderer, on the playground's frame (docs/mvp.md).

// Test helpers outside `#[test]` functions may unwrap.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::rc::Rc;

use desen_core::engine::style::{ScrollState, layout_style, visuals};
use desen_core::layout::{self, Layout, LayoutTree, NoText};
use desen_core::paint::{FrameBuilder, GlyphOutline, GlyphSource, Node, PaintTree, Rect64, Window};
use desen_core::schema::Leaf;
use desen_core::value::{Color, Value};
use desen_frame::Size;
use desen_render_cpu::Renderer;

fn sym(name: &str) -> Value {
    Value::Symbol(Rc::from(name))
}

fn color(hex: u32) -> Value {
    Value::Color(Color { r: (hex >> 16) as u8, g: (hex >> 8) as u8, b: hex as u8, a: 255 })
}

/// One thing: its parent and its written leaves.
struct Thing {
    parent: Option<u32>,
    leaves: Vec<(&'static str, Value)>,
}

fn leaves_of(values: &[(&'static str, Value)]) -> impl FnMut(Leaf) -> Value + use<> {
    let authored = [
        ("layout.distribution.alignment", sym("stretch")),
        ("layout.distribution.justification", sym("start")),
        ("layout.distribution.distribution", sym("packed")),
        ("appearance.border.style", sym("solid")),
        ("appearance.border.alignment", sym("inside")),
    ];
    let map: BTreeMap<String, Value> =
        authored.iter().chain(values).map(|(k, v)| (k.to_string(), v.clone())).collect();
    move |leaf: Leaf| map.get(leaf.path()).cloned().unwrap_or(Value::None)
}

struct NoGlyphs;

impl GlyphSource for NoGlyphs {
    fn outline(&mut self, _face: u32, _glyph: u32) -> GlyphOutline {
        GlyphOutline { commands: Vec::new(), color_layers: None }
    }
}

fn playground() -> Vec<Thing> {
    let n = |v: f64| Value::Number(v);
    vec![
        // 0 playground
        Thing {
            parent: None,
            leaves: vec![
                ("geometry.size.width", sym("fill")),
                ("geometry.size.height", sym("fill")),
                ("layout.flow", sym("horizontal")),
                ("appearance.fill.color", color(0xFFFFFF)),
            ],
        },
        // 1 sidebar
        Thing {
            parent: Some(0),
            leaves: vec![
                ("geometry.size.width", n(240.0)),
                ("geometry.size.height", sym("fill")),
                ("appearance.fill.color", color(0xF7F7F7)),
                ("appearance.border.width.end", n(1.0)),
                ("appearance.border.color", color(0xE3E3E3)),
            ],
        },
        // 2 stage
        Thing {
            parent: Some(0),
            leaves: vec![
                ("geometry.size.width", sym("fill")),
                ("geometry.size.height", sym("fill")),
                ("layout.flow", sym("overlay")),
                ("appearance.clipping", Value::Boolean(true)),
            ],
        },
        // 3 workspace
        Thing {
            parent: Some(2),
            leaves: vec![
                ("geometry.size.width", sym("fill")),
                ("geometry.size.height", sym("fill")),
                ("layout.flow", sym("free")),
                ("appearance.fill.color", color(0xEDEDED)),
            ],
        },
        // 4 toolbar
        Thing {
            parent: Some(2),
            leaves: vec![
                ("geometry.position.y", n(-16.0)),
                ("geometry.position.alignment", sym("bottom")),
                ("geometry.size.width", n(132.0)),
                ("geometry.size.height", n(40.0)),
                ("appearance.fill.color", color(0xFFFFFF)),
                ("appearance.border.width.top", n(1.0)),
                ("appearance.border.width.end", n(1.0)),
                ("appearance.border.width.bottom", n(1.0)),
                ("appearance.border.width.start", n(1.0)),
                ("appearance.border.color", color(0xD9D9D9)),
                ("appearance.border.radius.top-start", n(8.0)),
                ("appearance.border.radius.top-end", n(8.0)),
                ("appearance.border.radius.bottom-end", n(8.0)),
                ("appearance.border.radius.bottom-start", n(8.0)),
            ],
        },
        // 5 properties panel
        Thing {
            parent: Some(0),
            leaves: vec![
                ("geometry.size.width", n(320.0)),
                ("geometry.size.height", sym("fill")),
                ("appearance.fill.color", color(0xF7F7F7)),
                ("appearance.border.width.start", n(1.0)),
                ("appearance.border.color", color(0xE3E3E3)),
            ],
        },
    ]
}

fn render(things: &[Thing], width: u32, height: u32, density: f64) -> Vec<u8> {
    let mut tree = LayoutTree::new();
    for (id, thing) in things.iter().enumerate() {
        let children = things.iter().any(|t| t.parent == Some(id as u32));
        let style =
            layout_style(&mut leaves_of(&thing.leaves), ScrollState::default(), false, children).unwrap();
        match thing.parent {
            None => tree.insert_root(id as u32, style).unwrap(),
            Some(parent) => tree.insert_child(parent, id as u32, style).unwrap(),
        }
    }
    let mut layout = Layout::new();
    let env = layout::Environment {
        viewport: layout::Size { width: f64::from(width) / density, height: f64::from(height) / density },
        density,
        direction: layout::Direction::Ltr,
    };
    layout.compute(&tree, &env, &mut NoText);

    let mut paint = PaintTree::new();
    let mut ids = Vec::new();
    for (id, thing) in things.iter().enumerate() {
        let frame = layout.node(id as u32).unwrap().frame;
        let mut node = Node::new(
            id as u64 + 1,
            Rect64 { x: frame.x, y: frame.y, width: frame.width, height: frame.height },
        );
        let v = visuals(&mut leaves_of(&thing.leaves), false, frame.width, frame.height);
        node.fill_color = v.fill_color;
        node.radii = v.radii;
        node.border = v.border;
        node.clipping = v.clipping;
        let parent = thing.parent.map(|p| ids[p as usize]);
        ids.push(paint.push(parent, node).unwrap());
    }
    let frame = FrameBuilder::new()
        .build(&paint, Window { size: Size { width, height }, density }, &mut NoGlyphs)
        .expect("a first frame");
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    Renderer::new().render(&frame, &mut pixels).unwrap();
    pixels
}

fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
}

#[test]
fn the_playground_frame_draws_where_layout_puts_it() {
    let (w, h) = (1280, 800);
    let pixels = render(&playground(), w, h, 1.0);
    if std::env::var_os("DESEN_WRITE_RGBA").is_some() {
        std::fs::write(concat!(env!("CARGO_TARGET_TMPDIR"), "/pipeline.rgba"), &pixels).unwrap();
    }
    assert_eq!(pixel(&pixels, w, 10, 10), [0xF7, 0xF7, 0xF7, 255], "sidebar");
    assert_eq!(pixel(&pixels, w, 239, 10), [0xE3, 0xE3, 0xE3, 255], "sidebar end border");
    assert_eq!(pixel(&pixels, w, 600, 300), [0xED, 0xED, 0xED, 255], "workspace");
    assert_eq!(pixel(&pixels, w, 1270, 10), [0xF7, 0xF7, 0xF7, 255], "properties panel");
    assert_eq!(pixel(&pixels, w, 960, 10), [0xE3, 0xE3, 0xE3, 255], "properties start border");
    // The toolbar: 132 × 40, centred in the 720 px stage, 16 px above its bottom.
    let (tx, ty) = (240 + (720 - 132) / 2, 800 - 16 - 40);
    assert_eq!(pixel(&pixels, w, tx + 66, ty + 20), [0xFF, 0xFF, 0xFF, 255], "toolbar inside");
    assert_eq!(pixel(&pixels, w, tx + 66, ty), [0xD9, 0xD9, 0xD9, 255], "toolbar top border");
    assert_eq!(pixel(&pixels, w, tx, ty), [0xED, 0xED, 0xED, 255], "toolbar corner is rounded off");
}

#[test]
fn density_two_scales_everything() {
    let pixels = render(&playground(), 2560, 1600, 2.0);
    assert_eq!(pixel(&pixels, 2560, 20, 20), [0xF7, 0xF7, 0xF7, 255]);
    assert_eq!(pixel(&pixels, 2560, 478, 20), [0xE3, 0xE3, 0xE3, 255], "1 px border is 2 device px");
    assert_eq!(pixel(&pixels, 2560, 1200, 600), [0xED, 0xED, 0xED, 255]);
}
