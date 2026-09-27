//! THING_DEPTH (07 §8.7, §16) at the pipeline's boundary: a scene that
//! lists deeper things has them left out and reported.

use super::*;
use crate::runtime::THING_DEPTH;

/// A chain of `len` things, ids 1 to `len`, each the only child of the one
/// before and 1 px inside its padding: the thing at depth d sits at (d, d).
fn chain(len: u64) -> Rc<RefCell<Fake>> {
    let mut fake = Fake::default();
    for id in 1..=len {
        let parent = (id > 1).then(|| id - 1);
        let leaves = [
            ("layout.distribution.padding.top", n(1.0)),
            ("layout.distribution.padding.start", n(1.0)),
            ("layout.distribution.padding.end", n(1.0)),
            ("layout.distribution.padding.bottom", n(1.0)),
            ("appearance.fill.color", hex(0xFFFFFF)),
        ];
        fake.add(id, parent, &leaves);
    }
    Rc::new(RefCell::new(fake))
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
