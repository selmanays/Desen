//! THING_DEPTH (07 §8.7, §16) at the pipeline's boundary: a thing tree at
//! the limit is laid out, painted and hit-tested on the web's 1 MiB stack,
//! and a scene that lists deeper things has them left out and reported.

use super::*;
use crate::base::archive::{Archive, Entry};
use crate::engine::hit::hit_test;
use crate::runtime::THING_DEPTH;

/// The stack of the WebAssembly build.
const WEB_STACK: usize = 1 << 20;

/// A chain of `len` things, ids 1 to `len`, each the only child of the one
/// before and 1 px inside its padding: the thing at depth d sits at (d, d).
/// Each wraps its children, the flow whose level takes the layout solver
/// the most stack. The last is a 20 × 20 label that shows a pointer cursor,
/// so text is shaped at the bottom of the recursion.
fn chain(len: u64) -> Rc<RefCell<Fake>> {
    let mut fake = Fake::default();
    for id in 1..=len {
        let parent = (id > 1).then(|| id - 1);
        let mut leaves = vec![
            ("layout.flow", sym("wrap")),
            ("layout.distribution.padding.top", n(1.0)),
            ("layout.distribution.padding.start", n(1.0)),
            ("layout.distribution.padding.end", n(1.0)),
            ("layout.distribution.padding.bottom", n(1.0)),
            ("appearance.fill.color", hex(0xFFFFFF)),
        ];
        if id == len {
            leaves.extend([
                ("geometry.size.width", n(20.0)),
                ("geometry.size.height", n(20.0)),
                ("appearance.fill.color", hex(0x0D99FF)),
                ("content.text.value", text("Deep")),
                ("interaction.cursor", sym("pointer")),
            ]);
        }
        fake.add(id, parent, &leaves);
    }
    Rc::new(RefCell::new(fake))
}

/// Layout recurses once per level; paint, hit-testing and semantics walk
/// the tree without recursion.
#[test]
fn a_tree_at_the_depth_limit_lays_out_paints_and_hit_tests_on_the_web_stack() {
    let run = std::thread::Builder::new().stack_size(WEB_STACK).spawn(|| {
        let deepest = THING_DEPTH as u64 + 1;
        let fake = chain(deepest);
        let (mut engine, out) = started(&fake, 800.0, 600.0);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(engine.pipeline().things().count(), THING_DEPTH + 1);
        let depth = THING_DEPTH as f64;
        let deep = bounds(&engine, deepest);
        assert_eq!((deep.x, deep.y, deep.width, deep.height), (depth, depth, 20.0, 20.0));
        let fills = rect_fills(&frame_parts(&out));
        assert_eq!(fills.len(), THING_DEPTH + 1);
        assert_eq!(fills.last(), Some(&rgba(0x0D99FF)));
        let at = crate::layout::Point::new(depth + 10.0, depth + 10.0);
        assert_eq!(hit_test(&engine.pipeline().hits, at), Some(deepest));
        // Input routing finds it too: the pointer over it takes its cursor.
        engine.send(pointer(3.0, 1, PointerPhase::Move, at.x as f32, at.y as f32));
        let out = tick(&mut engine, 4.0);
        assert_eq!(out.requests, [Request::Cursor { kind: Cursor::Pointer, image: None }]);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    });
    run.unwrap().join().unwrap();
}

/// A scene other than the runtime may list things deeper than THING_DEPTH:
/// the pipeline leaves each out with its subtree, so layout, paint,
/// hit-testing and semantics never see them, and reports it once.
#[test]
fn deeper_things_of_a_scene_are_left_out_and_reported_once() {
    // Things 1 to 257 are at depths 0 to 256; 258 and 259 are deeper.
    let deepest = THING_DEPTH as u64 + 1;
    let last = deepest + 2;
    let fake = chain(last);
    // A sibling of the deepest listed thing, at the limit too.
    let sibling = 1000;
    fake.borrow_mut().add(sibling, Some(deepest - 1), &[]);
    let (mut engine, out) = started(&fake, 800.0, 600.0);
    let codes: Vec<&str> = out.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, ["R7214"], "one report for the subtree");
    let listed: Vec<ThingId> = engine.pipeline().things().collect();
    assert_eq!(listed.len(), THING_DEPTH + 2);
    assert_eq!(listed.last(), Some(&sibling));
    for left_out in deepest + 1..=last {
        assert_eq!(engine.pipeline().node_of(left_out), None);
        assert!(!engine.pipeline().hits.iter().any(|h| h.id == left_out));
    }
    let node = engine.pipeline().node_of(deepest).unwrap();
    assert!(engine.pipeline().tree().children(node).is_empty());
    // Laid out again, the scene still lists them: no second report.
    fake.borrow_mut().set(1, "appearance.fill.color", hex(0xF24822));
    engine.send(pointer(3.0, 1, PointerPhase::Move, 790.0, 590.0));
    let out = tick(&mut engine, 4.0);
    assert!(out.frame.is_some());
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}

/// `nest`: an instance of itself under four wrapping things, so every
/// instance is five levels deeper than the one before and THING_DEPTH stops
/// the recursion long before RECURSION_DEPTH does.
fn nest_template() -> String {
    let mut text = String::from("thing nest\n  structure.template: true\n");
    let mut indent = String::from("  ");
    for child in ["a", "b", "c", "d", "inner"] {
        for line in [
            "layout.flow: wrap",
            "layout.flow.wrap.line-alignment: start",
            "layout.distribution.padding: 1",
            "appearance.fill.color: #FFFFFF",
        ] {
            text += &format!("{indent}{line}\n");
        }
        text += &format!("\n{indent}thing {child}\n");
        indent += "  ";
    }
    text + &format!("{indent}structure.instance: nest\n{indent}structure.each: [1]\n")
}

/// The runtime's own scene on the web's stack: mounting, which recurses
/// once per level too, then layout, paint and input routing of a package
/// whose thing tree reaches the limit.
#[test]
fn a_package_that_reaches_the_depth_limit_runs_on_the_web_stack() {
    let run = std::thread::Builder::new().stack_size(WEB_STACK).spawn(|| {
        let template = nest_template();
        let files = [
            ("package.dsn", MANIFEST),
            ("templates/nest.dsn", template.as_str()),
            ("screens/home.dsn", "thing home\n  thing top\n    structure.instance: nest\n"),
        ];
        let entries = files.iter().map(|(path, text)| Entry {
            path: path.to_string(),
            bytes: crate::test_design::source(path, text).into_bytes(),
        });
        let archive = Archive::from_entries(entries.collect()).unwrap().to_bytes();
        let mut engine = Engine::new();
        let load = Load { archive, hash: None, bindings: None };
        let Reply::Load(result) = engine.send(Message { t: 1.0, body: MessageBody::Load(load) }) else {
            panic!("a load result")
        };
        assert!(result.ok, "{:?}", result.diagnostics);
        engine.send(launch(1.0, 800.0, 600.0));
        let out = tick(&mut engine, 2.0);
        let codes: Vec<&str> = out.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert_eq!(codes, ["R7214"], "the `a` of the deepest `nest`");
        assert!(out.frame.is_some());
        // One thing per depth, the deepest last in pre-order.
        let things: Vec<ThingId> = engine.pipeline().things().collect();
        assert_eq!(things.len(), THING_DEPTH + 1);
        let deepest = *things.last().unwrap();
        let identity = engine.identity(deepest).unwrap();
        assert!(identity.ends_with("/d/inner[1]"), "{identity}");
        let deep = bounds(&engine, deepest);
        let center = crate::layout::Point::new(deep.x + deep.width / 2.0, deep.y + deep.height / 2.0);
        assert_eq!(hit_test(&engine.pipeline().hits, center), Some(deepest));
        engine.send(pointer(3.0, 1, PointerPhase::Move, center.x as f32, center.y as f32));
        assert!(tick(&mut engine, 4.0).diagnostics.is_empty());
    });
    run.unwrap().join().unwrap();
}
