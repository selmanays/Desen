//! How the engine scales with the length of a keyed list: a virtualizing
//! scroller of N product cards (a box and three texts each) keyed by
//! `$item.id`, driven through the engine the way the web shell drives it,
//! with every frame rendered by the CPU renderer. Timing only; run in
//! release mode with `--release -p desen-shell-web --test lists list_times
//! -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

#[path = "../../desen-core/tests/support/environment.rs"]
mod test_host;

// Test helpers outside `#[test]` functions may unwrap.

use std::time::Instant;

use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply};
use desen_frame::{
    Input, InputKind, Launch, Message, MessageBody, Modifiers, Point, PointerButton, PointerInput,
    PointerPhase, PointerType, Viewport,
};
use desen_render_cpu::Renderer;

const W: u32 = 1280;
const H: u32 = 800;
const ROOT: &str = "screens/shop.dsn#shop";

/// The list's lengths, and how many times each list edit is timed.
const SIZES: [usize; 2] = [1_000, 10_000];
const REPS: usize = 5;

fn package(n: usize) -> Vec<u8> {
    let manifest = "desen 1\n\npackage bench/shop\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: shop\n";
    let types = "type Product key id\n  id: text\n  title: text\n  brand: text\n  price: number\n";
    let card = "thing product-card\n  geometry.position: relative\n  geometry.size.width: fit\n  geometry.size.height: fit\n  layout.child.shrink: 1\n  layout.flow: vertical\n  layout.distribution.alignment: stretch\n  layout.distribution.justification: start\n  layout.distribution.distribution: packed\n  appearance.border.style: solid\n  appearance.border.alignment: inside\n  layout.distribution.gap: 4\n  layout.distribution.padding: 12\n  appearance.fill.color: #FFFFFF\n  appearance.border.width: 1\n  appearance.border.color: #E3E3E3\n  appearance.border.radius: 8\n  structure.template: true\n  structure.parameters: { $brand: text = \"\", $price: number = 0, $title: text = \"\" }\n  structure.example: { title: \"Phone\", brand: \"Acme\", price: 10 }\n\n  thing title\n    geometry.position: relative\n    geometry.size.width: fit\n    geometry.size.height: fit\n    layout.child.shrink: 1\n    content.text.font: sans\n    content.text.alignment: start\n    content.text.vertical-alignment: top\n    content.text.wrapping: words\n    content.text.overflow: visible\n    content.text.value: $title\n    content.text.size: 14\n    content.text.weight: 600\n    content.text.fill: #1E1E1E\n\n  thing brand\n    geometry.position: relative\n    geometry.size.width: fit\n    geometry.size.height: fit\n    layout.child.shrink: 1\n    content.text.font: sans\n    content.text.weight: 400\n    content.text.alignment: start\n    content.text.vertical-alignment: top\n    content.text.wrapping: words\n    content.text.overflow: visible\n    content.text.value: $brand\n    content.text.size: 12\n    content.text.fill: #6B6B6B\n\n  thing price\n    geometry.position: relative\n    geometry.size.width: fit\n    geometry.size.height: fit\n    layout.child.shrink: 1\n    content.text.font: sans\n    content.text.weight: 400\n    content.text.alignment: start\n    content.text.vertical-alignment: top\n    content.text.wrapping: words\n    content.text.overflow: visible\n    content.text.value: \"{$price} TL\"\n    content.text.size: 14\n    content.text.fill: #F27A1A\n";
    let last = n - 1;
    let screen = format!(
        "page shop\n\nthing shop\n  geometry.position: relative\n  layout.child.shrink: 1\n  layout.flow: vertical\n  layout.distribution.alignment: stretch\n  layout.distribution.justification: start\n  layout.distribution.distribution: packed\n  structure.screen: true\n  geometry.size: fill\n  appearance.fill.color: #F5F5F5\n  state.local: {{\n    $gen: number = 0,\n    $items: list<Product> = map(range({n}), $i -> {{ id: \"p{{$i}}\", title: \"Product {{$i}}\", brand: \"Brand {{$i}}\", price: $i * 3 + 9 }}),\n  }}\n\n  thing controls\n    geometry.position: relative\n    geometry.size.width: fit\n    geometry.size.height: fit\n    layout.child.shrink: 1\n    layout.distribution.alignment: stretch\n    layout.distribution.justification: start\n    layout.distribution.distribution: packed\n    layout.flow: horizontal\n    layout.distribution.gap: 8\n    layout.distribution.padding: 8\n\n    thing edit\n      geometry.position: relative\n      geometry.size.width: fit\n      geometry.size.height: fit\n      layout.child.shrink: 1\n      content.text.font: sans\n      content.text.weight: 400\n      content.text.size: 14\n      content.text.alignment: start\n      content.text.vertical-alignment: top\n      content.text.wrapping: words\n      content.text.overflow: visible\n      content.text.fill: #1E1E1E\n      layout.distribution.padding: 4\n      content.text.value: \"edit\"\n      interaction.pointer.click: [\n        set $items[{last}].title = \"Edited {{$gen}}\",\n        set $gen = $gen + 1,\n      ]\n\n    thing append\n      geometry.position: relative\n      geometry.size.width: fit\n      geometry.size.height: fit\n      layout.child.shrink: 1\n      content.text.font: sans\n      content.text.weight: 400\n      content.text.size: 14\n      content.text.alignment: start\n      content.text.vertical-alignment: top\n      content.text.wrapping: words\n      content.text.overflow: visible\n      content.text.fill: #1E1E1E\n      layout.distribution.padding: 4\n      content.text.value: \"append\"\n      interaction.pointer.click: [\n        add {{ id: \"a{{$gen}}\", title: \"Added {{$gen}}\", brand: \"New\", price: 1 }} to $items,\n        set $gen = $gen + 1,\n      ]\n\n    thing replace-values\n      geometry.position: relative\n      geometry.size.width: fit\n      geometry.size.height: fit\n      layout.child.shrink: 1\n      content.text.font: sans\n      content.text.weight: 400\n      content.text.size: 14\n      content.text.alignment: start\n      content.text.vertical-alignment: top\n      content.text.wrapping: words\n      content.text.overflow: visible\n      content.text.fill: #1E1E1E\n      layout.distribution.padding: 4\n      content.text.value: \"replace values\"\n      interaction.pointer.click: [\n        set $gen = $gen + 1,\n        set $items = map(range({n}), $i -> {{ id: \"p{{$i}}\", title: \"Round {{$gen}} {{$i}}\", brand: \"Brand {{$i}}\", price: $i + $gen }}),\n      ]\n\n    thing replace-keys\n      geometry.position: relative\n      geometry.size.width: fit\n      geometry.size.height: fit\n      layout.child.shrink: 1\n      content.text.font: sans\n      content.text.weight: 400\n      content.text.size: 14\n      content.text.alignment: start\n      content.text.vertical-alignment: top\n      content.text.wrapping: words\n      content.text.overflow: visible\n      content.text.fill: #1E1E1E\n      layout.distribution.padding: 4\n      content.text.value: \"replace keys\"\n      interaction.pointer.click: [\n        set $gen = $gen + 1,\n        set $items = map(range({n}), $i -> {{ id: \"g{{$gen}}-{{$i}}\", title: \"Fresh {{$gen}} {{$i}}\", brand: \"Brand {{$i}}\", price: $i }}),\n      ]\n\n  thing list\n    geometry.position: relative\n    layout.child.shrink: 1\n    layout.flow: vertical\n    layout.distribution.alignment: stretch\n    layout.distribution.justification: start\n    layout.distribution.distribution: packed\n    scroll.axis: vertical\n    scroll.pan.bounds: content\n    scroll.overscroll.chain: true\n    scroll.scrollbar.visibility: auto\n    scroll.scrollbar.thickness: 6\n    scroll.scrollbar.color: #80808099\n    geometry.size: fill\n    layout.distribution.gap: 8\n    layout.distribution.padding: 16\n    scroll.scrollable: true\n\n    thing card\n      brand: $item.brand\n      price: $item.price\n      title: $item.title\n      structure.instance: product-card\n      structure.each: $items as $item key $item.id\n"
    );
    let files = [
        ("package.dsn", manifest.to_string()),
        ("types.dsn", types.to_string()),
        ("templates/product-card.dsn", card.to_string()),
        ("pages/shop.dsn", screen),
    ];
    let entries = files.into_iter().map(|(path, text)| Entry { path: path.into(), bytes: text.into_bytes() });
    Archive::from_entries(entries.collect()).unwrap().to_bytes()
}

/// The shop list on the engine, with its clock and a CPU renderer.
struct Shop {
    engine: Engine,
    renderer: Renderer,
    pixels: Vec<u8>,
    t: f64,
    next_id: u64,
}

impl Shop {
    fn launch(n: usize) -> Shop {
        let mut engine = Engine::new();
        let load = desen_frame::Load { archive: package(n), hash: None, bindings: None };
        let reply = engine.send(Message { t: 1.0, body: MessageBody::Load(load) });
        assert!(matches!(reply, Reply::Load(ref r) if r.ok), "{reply:?}");
        let mut environment = test_host::environment();
        environment.viewport =
            Viewport { width: f64::from(W), height: f64::from(H), safe_area: environment.viewport.safe_area };
        let launch =
            Launch { seed: 0x5eed, environment, storage: Vec::new(), deep_link: None, cursors: Vec::new() };
        engine.send(Message { t: 2.0, body: MessageBody::Launch(launch) });
        let mut shop = Shop {
            engine,
            renderer: Renderer::new(),
            pixels: vec![0; (W * H * 4) as usize],
            t: 3.0,
            next_id: 1,
        };
        shop.tick();
        shop
    }

    fn tick(&mut self) {
        self.t += 16.0;
        let reply = self.engine.send(Message { t: self.t, body: MessageBody::Tick });
        let Reply::Tick(out) = reply else { panic!("a tick answers with a tick") };
        let errors: Vec<_> =
            out.diagnostics.iter().filter(|d| d.severity == desen_frame::Severity::Error).collect();
        assert!(errors.is_empty(), "runtime errors: {errors:#?}");
        if let Some(frame) = &out.frame {
            self.renderer.render(frame, &mut self.pixels).unwrap();
        }
    }

    fn input(&mut self, kind: InputKind) {
        self.t += 1.0;
        let id = self.next_id;
        self.next_id += 1;
        self.engine.send(Message { t: self.t, body: MessageBody::Input(Input { id, kind }) });
    }

    fn pointer(&mut self, phase: PointerPhase, (x, y): (f32, f32)) {
        let button = matches!(phase, PointerPhase::Down | PointerPhase::Up).then_some(PointerButton::Primary);
        let buttons = if phase == PointerPhase::Down { vec![PointerButton::Primary] } else { Vec::new() };
        self.input(InputKind::Pointer(PointerInput {
            kind: phase,
            pointer: 1,
            pointer_type: PointerType::Mouse,
            button,
            buttons,
            position: Point { x, y },
            pressure: 0.0,
            modifiers: Modifiers::default(),
        }));
    }

    fn click(&mut self, control: &str) {
        let at = self.center(&format!("{ROOT}/controls/{control}"));
        for phase in [PointerPhase::Move, PointerPhase::Down, PointerPhase::Up] {
            self.pointer(phase, at);
        }
    }

    fn wheel(&mut self, dy: f32) {
        let (x, y) = self.center(&format!("{ROOT}/list"));
        self.input(InputKind::Wheel(desen_frame::WheelInput {
            position: Point { x, y },
            delta: Point { x: 0.0, y: dy },
            unit: desen_frame::WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: desen_frame::WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
    }

    fn center(&self, identity: &str) -> (f32, f32) {
        let thing = self.engine.find(identity).unwrap_or_else(|| panic!("no {identity}"));
        let b = self.engine.bounds(thing).expect("laid out");
        ((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32)
    }

    fn things(&self) -> usize {
        self.engine.pipeline().things().count()
    }

    /// The median time of `reps` runs of `op` and the frame that handles
    /// it, followed each time by one more frame (not timed).
    fn time(&mut self, reps: usize, mut op: impl FnMut(&mut Shop)) -> f64 {
        let mut times: Vec<f64> = (0..reps)
            .map(|_| {
                op(self);
                let start = Instant::now();
                self.tick();
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                self.tick();
                ms
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    }
}

#[test]
#[ignore = "measurement"]
fn list_times() {
    for n in SIZES {
        let start = Instant::now();
        let mut shop = Shop::launch(n);
        let launch = start.elapsed().as_secs_f64() * 1000.0;
        // Every item is a mounted card of four things; culled ones too (S7).
        assert!(shop.things() > 4 * n, "{} things for {n} items", shop.things());
        let report = |label: &str, ms: f64| {
            println!("n={n:<6} {label:<28} {ms:9.2} ms  {:7.2} µs/item", ms * 1000.0 / n as f64);
        };
        report("load, launch, first frame", launch);
        report("wheel 300 px", shop.time(REPS, |s| s.wheel(300.0)));
        let before = shop.things();
        report("edit the last item", shop.time(REPS, |s| s.click("edit")));
        assert_eq!(shop.things(), before, "an edit keeps every card");
        report("append an item", shop.time(REPS, |s| s.click("append")));
        assert_eq!(shop.things(), before + 4 * REPS, "every append adds a card");
        report("replace (same keys)", shop.time(REPS, |s| s.click("replace-values")));
        assert_eq!(shop.things(), before, "the appended cards went");
        report("replace (new keys)", shop.time(REPS, |s| s.click("replace-keys")));
        assert_eq!(shop.things(), before, "every card remounted");
    }
}
