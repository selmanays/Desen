//! Full rendering and hit-testing compared with a fully laid-out scene.
//! The reference removes only internal `each` metadata. Offscreen frame
//! parts may differ; actual pixels inside the host window must agree.

use super::*;
use desen_render_cpu::Renderer;

#[derive(Debug, Clone, Copy)]
enum Case {
    ZeroWidth,
    ZeroHeight,
    Overflow,
    Absolute,
    Clipped,
    Fixed,
    Border,
    Text,
    StickyAncestor,
    VisibleText,
}

fn fixture(case: Case, full: bool) -> Rc<RefCell<Fake>> {
    let mut fake = Fake::default();
    fake.add(
        1,
        None,
        &[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", sym("fill")),
            ("appearance.fill.color", hex(0xFFFFFF)),
        ],
    );
    let horizontal = matches!(case, Case::ZeroHeight);
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(160.0)),
            ("geometry.size.height", n(100.0)),
            ("layout.flow", sym(if horizontal { "horizontal" } else { "vertical" })),
            ("layout.distribution.alignment", sym("start")),
            ("scroll.scrollable", Value::Boolean(true)),
            ("scroll.axis", sym(if horizontal { "horizontal" } else { "vertical" })),
            ("scroll.zoom.min", n(0.5)),
            ("scroll.zoom.max", n(2.0)),
            ("scroll.scrollbar.visibility", sym("hidden")),
            ("appearance.fill.color", hex(0xEEEEEE)),
        ],
    );
    let far = matches!(case, Case::Overflow | Case::Absolute | Case::Clipped | Case::Fixed);
    if far {
        fake.add(3, Some(2), &[("geometry.size.width", n(100.0)), ("geometry.size.height", n(300.0))]);
    }
    let (width, height) = match case {
        Case::ZeroWidth => (0.0, 30.0),
        Case::ZeroHeight => (30.0, 0.0),
        Case::Text => (1.0, 30.0),
        _ => (100.0, 30.0),
    };
    fake.add(
        4,
        Some(2),
        &[
            ("geometry.size.width", n(width)),
            ("geometry.size.height", n(height)),
            ("layout.flow", sym("free")),
            ("appearance.clipping", Value::Boolean(matches!(case, Case::Clipped | Case::Fixed))),
        ],
    );
    fake.each(4, 7);
    match case {
        Case::Border => {
            fake.set(4, "geometry.position.x", n(-120.0));
            for path in [
                "appearance.border.width.top",
                "appearance.border.width.end",
                "appearance.border.width.bottom",
                "appearance.border.width.start",
            ] {
                fake.set(4, path, n(40.0));
            }
            fake.set(4, "appearance.border.alignment", sym("outside"));
            fake.set(4, "appearance.border.color", hex(0xFF0000));
        }
        Case::Text => {
            fake.set(4, "geometry.position.x", n(-40.0));
            fake.set(4, "content.text.value", text("WWWWWWWWWWW"));
            fake.set(4, "content.text.wrapping", sym("off"));
            fake.set(4, "content.text.fill", hex(0xFF0000));
        }
        _ => {
            fake.add(
                5,
                Some(4),
                &[
                    ("geometry.size.width", n(width)),
                    ("geometry.size.height", n(height)),
                    ("layout.flow", sym("free")),
                ],
            );
            fake.each(5, 8);
            fake.add(
                6,
                Some(5),
                &[
                    ("geometry.size.width", n(20.0)),
                    ("geometry.size.height", n(20.0)),
                    ("geometry.position.y", n(if far { -300.0 } else { 0.0 })),
                    (
                        "geometry.position",
                        sym(match case {
                            Case::Absolute => "absolute",
                            Case::Fixed => "fixed",
                            _ => "relative",
                        }),
                    ),
                    ("appearance.fill.color", hex(0xFF0000)),
                ],
            );
            if matches!(case, Case::Fixed) {
                fake.set(6, "geometry.position.y", n(0.0));
            }
        }
    }
    for index in 0..20 {
        let id = 10 + index;
        fake.add(
            id,
            Some(2),
            &[
                ("geometry.size.width", n(100.0)),
                ("geometry.size.height", n(30.0)),
                ("appearance.fill.color", hex(0x2277CC)),
            ],
        );
        fake.each(id, 7);
    }
    if full {
        for thing in &mut fake.things {
            thing.each = None;
        }
    }
    Rc::new(RefCell::new(fake))
}

struct Run {
    fake: Rc<RefCell<Fake>>,
    live: Live,
    engine: Engine,
    renderer: Renderer,
    pixels: Vec<u8>,
}

impl Run {
    fn new(case: Case, full: bool) -> Self {
        let fake = fixture(case, full);
        Self::from_fake(fake)
    }

    fn from_fake(fake: Rc<RefCell<Fake>>) -> Self {
        let live = Live::new(&fake);
        let mut engine = Engine::with_program(Box::new(live.clone()));
        engine.send(launch(1.0, 200.0, 150.0));
        Run { fake, live, engine, renderer: Renderer::new(), pixels: vec![0; 200 * 150 * 4] }
    }

    fn tick(&mut self, time: f64) -> TickOutput {
        let out = tick(&mut self.engine, time);
        if let Some(frame) = &out.frame {
            let report = self.renderer.render(frame, &mut self.pixels).unwrap();
            assert!(report.skipped.is_empty(), "comparison must render every part: {:?}", report.skipped);
        }
        out
    }

    fn scroll(&mut self, horizontal: bool, offset: f64, zoom: f64) {
        let mut fake = self.fake.borrow_mut();
        fake.set(
            2,
            "scroll.offset",
            pipeline::point_value(
                if horizontal { offset } else { 0.0 },
                if horizontal { 0.0 } else { offset },
            ),
        );
        fake.set(2, "scroll.zoom.value", n(zoom));
    }
}

fn sticky_fixture(full: bool) -> Rc<RefCell<Fake>> {
    let mut fake = Fake::default();
    fake.add(
        1,
        None,
        &[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", sym("fill")),
            ("appearance.fill.color", hex(0xFFFFFF)),
        ],
    );
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(160.0)),
            ("geometry.size.height", n(100.0)),
            ("scroll.scrollable", Value::Boolean(true)),
            ("scroll.axis", sym("vertical")),
            ("scroll.zoom.min", n(0.5)),
            ("scroll.zoom.max", n(2.0)),
            ("scroll.scrollbar.visibility", sym("hidden")),
            ("appearance.fill.color", hex(0xEEEEEE)),
        ],
    );
    fake.add(
        3,
        Some(2),
        &[
            ("geometry.position", sym("sticky")),
            ("geometry.position.z", n(1.0)),
            ("geometry.position.sticky.edges", Value::list(vec![sym("top")])),
            ("geometry.size.width", n(100.0)),
            ("geometry.size.height", n(80.0)),
        ],
    );
    fake.add(
        4,
        Some(3),
        &[
            ("geometry.size.width", n(50.0)),
            ("geometry.size.height", n(40.0)),
            ("appearance.fill.color", hex(0xFF0000)),
        ],
    );
    fake.each(4, 7);
    for index in 0..30 {
        let id = 10 + index;
        fake.add(
            id,
            Some(2),
            &[
                ("geometry.size.width", n(100.0)),
                ("geometry.size.height", n(30.0)),
                ("appearance.fill.color", hex(0x2277CC)),
            ],
        );
        fake.each(id, 8);
    }
    if full {
        for thing in &mut fake.things {
            thing.each = None;
        }
    }
    Rc::new(RefCell::new(fake))
}

#[test]
fn sticky_ancestors_keep_visible_virtual_descendants_in_pixels_and_hits() {
    let mut normal = Run::from_fake(sticky_fixture(false));
    let mut full = Run::from_fake(sticky_fixture(true));
    for (step, (offset, zoom)) in
        [(400.0, 1.0), (700.0, 2.0), (0.0, 0.5), (350.0, 1.0)].into_iter().enumerate()
    {
        let time = 10.0 + step as f64 * 10.0;
        for run in [&mut normal, &mut full] {
            run.scroll(false, offset, zoom);
            run.engine.send(pointer(time, step as u64 + 1, PointerPhase::Move, 10.0, 10.0));
        }
        let out = normal.tick(time + 1.0);
        let expected = full.tick(time + 1.0);
        assert_eq!(out.diagnostics, expected.diagnostics);
        assert_eq!(out.requests, expected.requests);
        assert!(full.pixels.chunks_exact(4).any(|p| p[0] > 200 && p[1] < 50 && p[2] < 50));
        compare(&normal, &full, Case::StickyAncestor);
        let item = normal.engine.pipeline.node_of(4).unwrap();
        assert!(!normal.engine.pipeline.layout.node(item).unwrap().culled);
        assert!(normal.engine.pipeline.things().any(|thing| {
            let node = normal.engine.pipeline.node_of(thing).unwrap();
            normal.engine.pipeline.layout.node(node).unwrap().culled
        }));
    }
}

#[test]
fn sticky_without_edges_keeps_flow_geometry() {
    let mut run = Run::from_fake(sticky_fixture(false));
    run.fake
        .borrow_mut()
        .things
        .iter_mut()
        .find(|thing| thing.id == 3)
        .unwrap()
        .leaves
        .remove("geometry.position.sticky.edges");
    run.scroll(false, 400.0, 1.0);
    run.tick(2.0);
    let bounds = run.engine.bounds(3).unwrap();
    assert_eq!(bounds.y, -400.0);
}

#[test]
fn authored_sticky_bottom_and_offset_place_the_real_content() {
    let mut fake = Fake::default();
    fake.add(1, None, &[("geometry.size.width", sym("fill")), ("geometry.size.height", sym("fill"))]);
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(160.0)),
            ("geometry.size.height", n(100.0)),
            ("scroll.scrollable", Value::Boolean(true)),
            ("scroll.axis", sym("vertical")),
            ("scroll.scrollbar.visibility", sym("hidden")),
        ],
    );
    fake.add(5, Some(2), &[("geometry.size.width", n(100.0)), ("geometry.size.height", n(1000.0))]);
    fake.add(
        3,
        Some(2),
        &[
            ("geometry.position", sym("sticky")),
            ("geometry.position.sticky.edges", Value::list(vec![sym("bottom")])),
            ("geometry.position.sticky.offset", n(7.0)),
            ("geometry.size.width", n(100.0)),
            ("geometry.size.height", n(40.0)),
            ("appearance.fill.color", hex(0xFF0000)),
        ],
    );
    let mut run = Run::from_fake(Rc::new(RefCell::new(fake)));
    run.scroll(false, 400.0, 1.0);
    let out = run.tick(2.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(run.engine.bounds(3).unwrap().y, 53.0);
    assert!(run.pixels.chunks_exact(4).any(|p| p[0] > 200 && p[1] < 50 && p[2] < 50));
}

fn visible_text_fixture(full: bool) -> Rc<RefCell<Fake>> {
    let mut fake = Fake::default();
    fake.add(
        1,
        None,
        &[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", sym("fill")),
            ("appearance.fill.color", hex(0xFFFFFF)),
        ],
    );
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(160.0)),
            ("geometry.size.height", n(100.0)),
            ("scroll.scrollable", Value::Boolean(true)),
            ("scroll.axis", sym("vertical")),
            ("scroll.zoom.min", n(0.5)),
            ("scroll.zoom.max", n(2.0)),
            ("scroll.scrollbar.visibility", sym("hidden")),
            ("appearance.fill.color", hex(0xEEEEEE)),
        ],
    );
    for index in 0..30 {
        let id = 10 + index;
        fake.add(
            id,
            Some(2),
            &[
                ("geometry.size.width", n(20.0)),
                ("geometry.size.height", n(30.0)),
                ("content.text.value", text(&format!("jÁWW row {index}"))),
                ("content.text.size", n(12.0)),
                ("content.text.italic", Value::Boolean(index % 2 == 0)),
                ("content.text.tracking", n(if index % 3 == 0 { -1.5 } else { 0.0 })),
                ("content.text.wrapping", sym("off")),
                ("content.text.vertical-alignment", sym("center")),
                ("content.text.overflow", sym("visible")),
                ("content.text.fill", hex(0xFF0000)),
            ],
        );
        if !full {
            fake.each(id, 7);
        }
    }
    Rc::new(RefCell::new(fake))
}

#[test]
fn actual_visible_text_ink_is_culled_without_authored_clipping() {
    let mut normal = Run::from_fake(visible_text_fixture(false));
    let mut full = Run::from_fake(visible_text_fixture(true));
    for run in [&mut normal, &mut full] {
        run.engine.send(Message {
            t: 1.5,
            body: MessageBody::Environment(EnvironmentUpdate {
                density: Some(1.25),
                viewport: Some(environment(160.0, 120.0, 1.25).viewport),
                ..EnvironmentUpdate::default()
            }),
        });
    }
    for (step, (offset, zoom)) in [(0.0, 1.0), (300.0, 0.5), (400.0, 2.0), (0.0, 1.0)].into_iter().enumerate()
    {
        let time = 10.0 + step as f64 * 10.0;
        for run in [&mut normal, &mut full] {
            run.scroll(false, offset, zoom);
            run.engine.send(pointer(time, step as u64 + 1, PointerPhase::Move, 10.0, 10.0));
        }
        let out = normal.tick(time + 1.0);
        let expected = full.tick(time + 1.0);
        assert_eq!(out.diagnostics, expected.diagnostics);
        compare(&normal, &full, Case::VisibleText);
        let culled = (10..40)
            .filter(|&thing| {
                let node = normal.engine.pipeline.node_of(thing).unwrap();
                normal.engine.pipeline.layout.node(node).unwrap().culled
            })
            .count();
        assert!(culled > 0, "finite offscreen text must be culled automatically at {offset}/{zoom}");
    }
    for run in [&mut normal, &mut full] {
        let mut fake = run.fake.borrow_mut();
        fake.set(39, "content.text.value", text("jÁWW"));
        fake.set(39, "content.text.size", n(1400.0));
        fake.set(39, "content.text.vertical-alignment", sym("bottom"));
        fake.set(39, "content.text.fill", hex(0x0000FF));
    }
    for run in [&mut normal, &mut full] {
        run.engine.send(pointer(59.0, 10, PointerPhase::Move, 10.0, 10.0));
    }
    normal.tick(60.0);
    full.tick(60.0);
    assert!(full.pixels.chunks_exact(4).any(|p| p[2] > p[0].saturating_add(50)));
    compare(&normal, &full, Case::VisibleText);
    let changed = normal.engine.pipeline.node_of(39).unwrap();
    assert!(
        !normal.engine.pipeline.layout.node(changed).unwrap().culled,
        "changed ink reaches the viewport from outside its box"
    );
}

#[track_caller]
fn compare(normal: &Run, full: &Run, case: Case) {
    if let Some(index) =
        normal.pixels.chunks_exact(4).zip(full.pixels.chunks_exact(4)).position(|(a, b)| a != b)
    {
        panic!(
            "{case:?}: pixel ({}, {}) differs: {:?} != {:?}",
            index % 200,
            index / 200,
            &normal.pixels[index * 4..index * 4 + 4],
            &full.pixels[index * 4..index * 4 + 4]
        );
    }
    for y in (0..150).step_by(3) {
        for x in (0..200).step_by(3) {
            let point = crate::layout::Point::new(x as f64 + 0.5, y as f64 + 0.5);
            assert_eq!(
                hit::hit_test(&normal.engine.pipeline.hits, point),
                hit::hit_test(&full.engine.pipeline.hits, point),
                "{case:?}: hit at {point:?} differs"
            );
        }
    }
    let input_events = |run: &Run| {
        run.live
            .log
            .borrow()
            .iter()
            .filter(|(_, event)| event.starts_with("interaction."))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(input_events(normal), input_events(full), "{case:?}: input dispatch differs");
    assert_eq!(normal.fake.borrow().leaf(2, "scroll.offset"), full.fake.borrow().leaf(2, "scroll.offset"));
    assert_eq!(
        normal.fake.borrow().leaf(2, "scroll.zoom.value"),
        full.fake.borrow().leaf(2, "scroll.zoom.value")
    );
}

#[test]
fn automatic_culling_matches_full_rendering_and_hits_through_scroll_and_zoom() {
    for case in [
        Case::ZeroWidth,
        Case::ZeroHeight,
        Case::Overflow,
        Case::Absolute,
        Case::Clipped,
        Case::Fixed,
        Case::Border,
        Case::Text,
    ] {
        let mut normal = Run::new(case, false);
        let mut full = Run::new(case, true);
        let out = normal.tick(2.0);
        let expected = full.tick(2.0);
        assert_eq!(out.diagnostics, expected.diagnostics);
        compare(&normal, &full, case);
        if !matches!(case, Case::Clipped) {
            assert!(
                full.pixels
                    .chunks_exact(4)
                    .any(|p| p[0] > p[1].saturating_add(50) && p[0] > p[2].saturating_add(50)),
                "{case:?}: the reference must paint visible red content"
            );
        }
        assert!(
            normal.engine.pipeline.things().any(|thing| {
                let node = normal.engine.pipeline.node_of(thing).unwrap();
                normal.engine.pipeline.layout.node(node).unwrap().culled
            }),
            "the normal scene must actually cull offscreen copies"
        );
        for (step, (offset, zoom)) in
            [(0.0, 2.0), (120.0, 1.0), (50.0, 0.5), (0.0, 1.0)].into_iter().enumerate()
        {
            let time = 10.0 + step as f64 * 10.0;
            for run in [&mut normal, &mut full] {
                run.scroll(matches!(case, Case::ZeroHeight), offset, zoom);
                run.engine.send(pointer(time, step as u64 + 1, PointerPhase::Move, 10.0, 10.0));
            }
            let out = normal.tick(time + 1.0);
            let expected = full.tick(time + 1.0);
            assert_eq!(out.inputs, expected.inputs);
            assert_eq!(out.requests, expected.requests);
            assert_eq!(out.diagnostics, expected.diagnostics);
            compare(&normal, &full, case);
        }
    }
}
