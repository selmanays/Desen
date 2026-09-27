//! The engine end to end without a runtime: a fake scene → `Engine` ticks
//! → Frames → the CPU renderer → pixels, through the web shell. The frames
//! are written to `target/engine-tests/` for looking at.

// Test helpers outside `#[test]` functions may unwrap.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::collections::BTreeMap;
use std::rc::Rc;

use desen_core::engine::Engine;
use desen_core::engine::scene::{Geometry, Scene, SceneThing, ThingId};
use desen_core::value::{Color, Value};
use desen_frame::{
    EnvironmentValues, Input, InputKind, Launch, Message, MessageBody, Modifiers, Point, PointerInput,
    PointerPhase, PointerType, Viewport,
};
use desen_render_cpu::Renderer;
use desen_shell_web::shell::Shell;
use desen_shell_web::wire::{Output, ShellRequest, decode_output};

fn sym(name: &str) -> Value {
    Value::Symbol(Rc::from(name))
}

fn text(value: &str) -> Value {
    Value::Text(Rc::from(value))
}

fn n(x: f64) -> Value {
    Value::Number(x)
}

fn hex(rgb: u32) -> Value {
    Value::Color(Color { r: (rgb >> 16) as u8, g: (rgb >> 8) as u8, b: rgb as u8, a: 255 })
}

struct Thing {
    id: ThingId,
    parent: Option<ThingId>,
    leaves: BTreeMap<&'static str, Value>,
}

/// Things with fixed leaves; everything else reads its schema default.
struct Fixed {
    things: Vec<Thing>,
}

impl Fixed {
    fn new() -> Self {
        Fixed { things: Vec::new() }
    }

    fn add(&mut self, parent: Option<ThingId>, leaves: &[(&'static str, Value)]) -> ThingId {
        let id = self.things.len() as ThingId + 1;
        self.things.push(Thing { id, parent, leaves: leaves.iter().cloned().collect() });
        id
    }
}

fn default_of(path: &str) -> Value {
    let default = desen_core::schema::entry(path).map_or("none", |e| e.default);
    desen_core::syntax::parse_expr(default).unwrap_or(Value::None)
}

impl Scene for Fixed {
    fn things(&mut self, out: &mut Vec<SceneThing>) {
        out.clear();
        out.extend(self.things.iter().map(|t| SceneThing { id: t.id, parent: t.parent, each: None }));
    }

    fn leaf(&mut self, _geometry: &Geometry<'_>, thing: ThingId, path: &str) -> Value {
        let found = self.things.iter().find(|t| t.id == thing).and_then(|t| t.leaves.get(path));
        found.cloned().unwrap_or_else(|| default_of(path))
    }

    fn set_readout(&mut self, _geometry: &Geometry<'_>, _thing: ThingId, _path: &str, _value: Value) -> bool {
        false
    }

    fn layout_changed(&mut self) {}
}

fn padding(all: f64) -> [(&'static str, Value); 4] {
    [
        ("layout.distribution.padding.top", n(all)),
        ("layout.distribution.padding.end", n(all)),
        ("layout.distribution.padding.bottom", n(all)),
        ("layout.distribution.padding.start", n(all)),
    ]
}

fn border(width: f64, rgb: u32) -> [(&'static str, Value); 5] {
    [
        ("appearance.border.width.top", n(width)),
        ("appearance.border.width.end", n(width)),
        ("appearance.border.width.bottom", n(width)),
        ("appearance.border.width.start", n(width)),
        ("appearance.border.color", hex(rgb)),
    ]
}

fn radius(r: f64) -> [(&'static str, Value); 4] {
    [
        ("appearance.border.radius.top-start", n(r)),
        ("appearance.border.radius.top-end", n(r)),
        ("appearance.border.radius.bottom-end", n(r)),
        ("appearance.border.radius.bottom-start", n(r)),
    ]
}

fn with(base: &[(&'static str, Value)], more: &[&[(&'static str, Value)]]) -> Vec<(&'static str, Value)> {
    let mut all = base.to_vec();
    for extra in more {
        all.extend_from_slice(extra);
    }
    all
}

/// The playground's panels as fixed values (screens/playground.dsn), with
/// its text: titles, a page row, the tool buttons and one property row.
fn playground() -> Fixed {
    let mut s = Fixed::new();
    let root = s.add(
        None,
        &[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", sym("fill")),
            ("layout.flow", sym("horizontal")),
            ("appearance.fill.color", hex(0xFFFFFF)),
        ],
    );
    let sidebar = s.add(
        Some(root),
        &[
            ("geometry.size.width", n(240.0)),
            ("geometry.size.height", sym("fill")),
            ("appearance.fill.color", hex(0xF7F7F7)),
            ("appearance.border.width.end", n(1.0)),
            ("appearance.border.color", hex(0xE3E3E3)),
        ],
    );
    let pages = s.add(Some(sidebar), &with(&[("layout.distribution.gap", n(2.0))], &[&padding(8.0)]));
    let title = |label: &str| {
        vec![
            ("layout.distribution.padding.start", n(8.0)),
            ("layout.distribution.padding.end", n(8.0)),
            ("layout.distribution.padding.top", n(4.0)),
            ("layout.distribution.padding.bottom", n(4.0)),
            ("content.text.value", text(label)),
            ("content.text.weight", n(600.0)),
            ("content.text.size", n(11.0)),
            ("content.text.fill", hex(0x6B6B6B)),
        ]
    };
    s.add(Some(pages), &title("Pages"));
    s.add(
        Some(pages),
        &with(
            &[
                ("layout.distribution.padding.start", n(8.0)),
                ("layout.distribution.padding.end", n(8.0)),
                ("layout.distribution.padding.top", n(4.0)),
                ("layout.distribution.padding.bottom", n(4.0)),
                ("appearance.fill.color", hex(0xDCEEFF)),
                ("content.text.value", text("Page 1")),
                ("content.text.weight", n(600.0)),
                ("content.text.size", n(12.0)),
                ("content.text.fill", hex(0x1E1E1E)),
                ("interaction.cursor", sym("pointer")),
            ],
            &[&radius(4.0)],
        ),
    );
    let stage = s.add(
        Some(root),
        &[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", sym("fill")),
            ("layout.flow", sym("overlay")),
            ("appearance.clipping", Value::Boolean(true)),
        ],
    );
    s.add(
        Some(stage),
        &[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", sym("fill")),
            ("layout.flow", sym("free")),
            ("appearance.fill.color", hex(0xEDEDED)),
            ("interaction.cursor", sym("crosshair")),
        ],
    );
    let toolbar = s.add(
        Some(stage),
        &with(
            &[
                ("geometry.position.y", n(-16.0)),
                ("geometry.position.alignment", sym("bottom")),
                ("layout.flow", sym("horizontal")),
                ("layout.distribution.gap", n(4.0)),
                ("appearance.fill.color", hex(0xFFFFFF)),
            ],
            &[&padding(4.0), &border(1.0, 0xD9D9D9), &radius(8.0)],
        ),
    );
    for (label, active) in [("Add", false), ("Select", true)] {
        s.add(
            Some(toolbar),
            &with(
                &[
                    ("geometry.size.height", n(32.0)),
                    ("layout.distribution.padding.start", n(12.0)),
                    ("layout.distribution.padding.end", n(12.0)),
                    ("appearance.fill.color", if active { hex(0x0D99FF) } else { Value::None }),
                    ("content.text.value", text(label)),
                    ("content.text.size", n(13.0)),
                    ("content.text.vertical-alignment", sym("center")),
                    ("content.text.fill", if active { hex(0xFFFFFF) } else { hex(0x1E1E1E) }),
                    ("interaction.cursor", sym("pointer")),
                ],
                &[&radius(6.0)],
            ),
        );
    }
    let panel = s.add(
        Some(root),
        &with(
            &[
                ("geometry.size.width", n(320.0)),
                ("geometry.size.height", sym("fill")),
                ("layout.distribution.gap", n(4.0)),
                ("appearance.fill.color", hex(0xF7F7F7)),
                ("appearance.border.width.start", n(1.0)),
                ("appearance.border.color", hex(0xE3E3E3)),
            ],
            &[&padding(8.0)],
        ),
    );
    s.add(Some(panel), &title("Properties"));
    let row = s.add(
        Some(panel),
        &[
            ("layout.distribution.gap", n(2.0)),
            ("layout.distribution.padding.top", n(4.0)),
            ("layout.distribution.padding.bottom", n(4.0)),
        ],
    );
    s.add(
        Some(row),
        &[
            ("content.text.value", text("appearance.fill.color")),
            ("content.text.size", n(11.0)),
            ("content.text.fill", hex(0x6B6B6B)),
        ],
    );
    s.add(
        Some(row),
        &with(
            &[
                ("layout.distribution.padding.start", n(6.0)),
                ("layout.distribution.padding.end", n(6.0)),
                ("layout.distribution.padding.top", n(4.0)),
                ("layout.distribution.padding.bottom", n(4.0)),
                ("appearance.fill.color", hex(0xFFFFFF)),
                ("content.text.font", sym("mono")),
                ("content.text.size", n(12.0)),
                ("content.text.fill", hex(0x1E1E1E)),
                ("input.value", text("#0D99FF")),
                ("input.type", sym("line")),
            ],
            &[&border(1.0, 0xD0D0D0), &radius(4.0)],
        ),
    );
    s
}

fn environment(width: f64, height: f64, density: f64) -> EnvironmentValues {
    let mut env = desen_core::engine::default_environment();
    env.viewport = Viewport { width, height, safe_area: env.viewport.safe_area };
    env.density = density;
    env
}

fn launch(width: f64, height: f64, density: f64) -> Message {
    Message {
        t: 1.0,
        body: MessageBody::Launch(Launch {
            seed: 1,
            environment: environment(width, height, density),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    }
}

fn shell(scene: Fixed) -> Shell {
    let engine = Engine::with_scene(Box::new(scene));
    Shell::new(Box::new(engine), Box::new(Renderer::new()), Box::new(Renderer::new()))
}

fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
}

/// Pixels in a box that are darker than `threshold` on every channel: ink.
fn ink(pixels: &[u8], width: u32, x0: u32, y0: u32, x1: u32, y1: u32, threshold: u8) -> usize {
    let mut count = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let [r, g, b, _] = pixel(pixels, width, x, y);
            if r < threshold && g < threshold && b < threshold {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn the_playground_panels_and_text_reach_the_pixels() {
    let (w, h) = (1280, 800);
    let mut shell = shell(playground());
    shell.send(launch(f64::from(w), f64::from(h), 1.0));
    let output = decode_output(shell.tick(2.0)).unwrap();
    let Output::Tick(report) = output else { panic!("a tick report") };
    assert!(report.frame.is_some());
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    let pixels = shell.pixels().to_vec();
    support::png::write("playground-skeleton", w, h, &pixels);

    assert_eq!(pixel(&pixels, w, 200, 400), [0xF7, 0xF7, 0xF7, 255], "sidebar");
    assert_eq!(pixel(&pixels, w, 239, 400), [0xE3, 0xE3, 0xE3, 255], "sidebar end border");
    assert_eq!(pixel(&pixels, w, 600, 300), [0xED, 0xED, 0xED, 255], "canvas");
    assert_eq!(pixel(&pixels, w, 1270, 400), [0xF7, 0xF7, 0xF7, 255], "properties panel");
    assert_eq!(pixel(&pixels, w, 960, 400), [0xE3, 0xE3, 0xE3, 255], "properties start border");
    // Text: "Pages" in the sidebar's first row, "Page 1" under it, the
    // property path and the input's mono value on the right.
    assert!(ink(&pixels, w, 16, 8, 80, 30, 0xB0) > 20, "Pages title glyphs");
    assert!(ink(&pixels, w, 16, 30, 80, 55, 0x60) > 20, "Page 1 glyphs");
    assert!(ink(&pixels, w, 968, 30, 1100, 50, 0xB0) > 30, "property path glyphs");
    assert!(ink(&pixels, w, 968, 50, 1100, 80, 0x60) > 20, "input value glyphs");
    // The active tool: white text on blue.
    let blue = (0..w * h).filter(|&i| pixel(&pixels, w, i % w, i / w) == [0x0D, 0x99, 0xFF, 255]).count();
    assert!(blue > 500, "the Select button");
}

#[test]
fn density_two_draws_sharper_text() {
    let mut shell = shell(playground());
    shell.send(launch(640.0, 400.0, 2.0));
    shell.tick(2.0);
    assert_eq!((shell.size().width, shell.size().height), (1280, 800));
    let pixels = shell.pixels().to_vec();
    support::png::write("playground-skeleton-2x", 1280, 800, &pixels);
    assert!(ink(&pixels, 1280, 32, 16, 160, 60, 0xB0) > 80, "Pages title glyphs at 2x");
}

#[test]
fn the_cursor_request_reaches_the_shell() {
    let mut shell = shell(playground());
    shell.send(launch(1280.0, 800.0, 1.0));
    shell.tick(2.0);
    let pointer = PointerInput {
        kind: PointerPhase::Move,
        pointer: 1,
        pointer_type: PointerType::Mouse,
        button: None,
        buttons: Vec::new(),
        position: Point { x: 600.0, y: 300.0 },
        pressure: 0.0,
        modifiers: Modifiers::default(),
    };
    shell.send(Message {
        t: 3.0,
        body: MessageBody::Input(Input { id: 9, kind: InputKind::Pointer(pointer) }),
    });
    let Output::Tick(report) = decode_output(shell.tick(4.0)).unwrap() else { panic!("a tick report") };
    assert_eq!(report.requests, [ShellRequest::Cursor { kind: desen_frame::Cursor::Crosshair, image: None }]);
}
