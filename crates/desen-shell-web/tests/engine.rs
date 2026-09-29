//! The engine end to end without a runtime: a fake scene → `Engine` ticks
//! → Frames → the CPU renderer → pixels, through the web shell. The frames
//! are written to `target/engine-tests/` for looking at.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../desen-core/tests/support/environment.rs"]
mod test_host;

// Test helpers outside `#[test]` functions may unwrap.

mod support;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use desen_core::engine::Engine;
use desen_frame::{
    EnvironmentValues, Input, InputKind, Launch, Message, MessageBody, Modifiers, Point, PointerInput,
    PointerPhase, PointerType, Viewport,
};
use desen_render_cpu::Renderer;
use desen_shell_web::shell::Shell;
use desen_shell_web::wire::{Output, ShellRequest, TickReport, decode_output};
use support::scene::{Fixed, Shared, playground, point};

fn environment(width: f64, height: f64, density: f64) -> EnvironmentValues {
    let mut env = test_host::environment();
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
    let engine = Engine::with_scene(scene);
    Shell::new(Box::new(engine), Box::new(Renderer::new()), Box::new(Renderer::new()))
}

fn report(bytes: &[u8]) -> TickReport {
    match decode_output(bytes).unwrap() {
        Output::Tick(report) => report,
        other => panic!("a tick report, got {other:?}"),
    }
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
    let mut shell = shell(playground(1).scene);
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
    let mut shell = shell(playground(1).scene);
    shell.send(launch(640.0, 400.0, 2.0));
    shell.tick(2.0);
    assert_eq!((shell.size().width, shell.size().height), (1280, 800));
    let pixels = shell.pixels().to_vec();
    support::png::write("playground-skeleton-2x", 1280, 800, &pixels);
    assert!(ink(&pixels, 1280, 32, 16, 160, 60, 0xB0) > 80, "Pages title glyphs at 2x");
}

#[test]
fn the_cursor_request_reaches_the_shell() {
    let mut shell = shell(playground(1).scene);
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

#[test]
fn the_properties_panel_virtualizes_and_scrolls() {
    let (w, h) = (1280, 800);
    let playground = playground(300);
    let panel = playground.panel;
    let shared = Shared(Rc::new(RefCell::new(playground.scene)));
    let engine = Engine::with_scene(shared.clone());
    let mut shell = Shell::new(Box::new(engine), Box::new(Renderer::new()), Box::new(Renderer::new()));
    shell.send(launch(f64::from(w), f64::from(h), 1.0));
    assert!(report(shell.tick(2.0)).frame.is_some());
    let before = shell.pixels().to_vec();
    support::png::write("playground-rows", w, h, &before);
    // Scroll the panel by writing its offset, as a two-way lvalue would.
    shared.0.borrow_mut().set(panel, "scroll.offset", point(0.0, 400.0));
    shell.send(pointer(3.0, 1, PointerPhase::Move, 600.0, 300.0));
    let scrolled = report(shell.tick(4.0));
    let frame = scrolled.frame.expect("the scrolled frame");
    assert!(!frame.damage.is_empty());
    let after = shell.pixels().to_vec();
    support::png::write("playground-rows-scrolled", w, h, &after);
    let panel_changed =
        (0..h).any(|y| (970..1270).any(|x| pixel(&before, w, x, y) != pixel(&after, w, x, y)));
    assert!(panel_changed, "the rows moved");
    let canvas_same = (0..h).all(|y| (300..900).all(|x| pixel(&before, w, x, y) == pixel(&after, w, x, y)));
    assert!(canvas_same, "the canvas did not change");
}

fn pointer(t: f64, id: u64, kind: PointerPhase, x: f32, y: f32) -> Message {
    let pointer = PointerInput {
        kind,
        pointer: 1,
        pointer_type: PointerType::Mouse,
        button: None,
        buttons: Vec::new(),
        position: Point { x, y },
        pressure: 0.0,
        modifiers: Modifiers::default(),
    };
    Message { t, body: MessageBody::Input(Input { id, kind: InputKind::Pointer(pointer) }) }
}

/// Frame times of a playground-sized scene: a row for every leaf of the
/// schema in the Properties panel. Run in release mode with
/// `--release -p desen-shell-web --test engine playground_frame_times -- --ignored --nocapture`.
#[test]
#[ignore]
fn playground_frame_times() {
    let (w, h) = (1280, 800);
    let playground = playground(usize::MAX);
    let things = playground.scene.len();
    let panel = playground.panel;
    let field = playground.first_field.expect("a field");
    let shared = Shared(Rc::new(RefCell::new(playground.scene)));
    let engine = Engine::with_scene(shared.clone());
    let mut shell = Shell::new(Box::new(engine), Box::new(Renderer::new()), Box::new(Renderer::new()));
    shell.send(launch(f64::from(w), f64::from(h), 1.0));
    let mut t = 2.0;
    let mut time = |shell: &mut Shell, label: &str| {
        let reads = shared.0.borrow().reads;
        let start = Instant::now();
        let out = report(shell.tick(t));
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let reads = shared.0.borrow().reads - reads;
        let damage = out.frame.as_ref().map_or(0, |f| f.damage.len());
        println!("{label:<24} {ms:8.2} ms {reads:8} leaf reads  {damage} damage rects");
        t += 16.0;
        t
    };
    println!("{things} things");
    let mut now = time(&mut shell, "first frame");
    now = time(&mut shell, "quiet frame").max(now);
    shell.send(pointer(now, 1, PointerPhase::Move, 600.0, 300.0));
    now = time(&mut shell, "pointer move");
    shared.0.borrow_mut().set(field, "input.value", support::scene::text("#F24822"));
    shell.send(pointer(now, 2, PointerPhase::Move, 601.0, 300.0));
    now = time(&mut shell, "one input value");
    for step in 1..=3u32 {
        shared.0.borrow_mut().set(panel, "scroll.offset", point(0.0, 300.0 * f64::from(step)));
        shell.send(pointer(now, 3 + u64::from(step), PointerPhase::Move, 600.0, 300.0));
        now = time(&mut shell, "panel scrolled 300 px");
    }
    assert!(now > 0.0);
}
