//! Retained layout inputs under repeated camera movement, against a scene
//! that reads every input afresh.

use super::*;
use crate::engine::pipeline::{Scrolled, View};
use crate::layout::{Direction, Point as LayoutPoint, Size as LayoutSize};

struct Marked {
    scene: Shared,
    cache: bool,
    clock: u64,
    changed: BTreeMap<ThingId, u64>,
}

impl Marked {
    fn new(cache: bool) -> Self {
        let mut fake = Fake::default();
        fake.add(
            1,
            None,
            &[
                ("geometry.size.width", n(240.0)),
                ("geometry.size.height", n(160.0)),
                ("scroll.scrollable", Value::Boolean(true)),
                ("scroll.axis", sym("both")),
                ("scroll.pan.bounds", sym("unbounded")),
                ("scroll.zoom.min", n(0.25)),
                ("scroll.zoom.max", n(8.0)),
            ],
        );
        fake.add(
            2,
            Some(1),
            &[
                ("geometry.size.width", n(600.0)),
                ("geometry.size.height", n(400.0)),
                ("layout.flow", sym("grid")),
                ("layout.flow.grid.columns", n(3.0)),
                ("layout.flow.grid.rows", Value::list(vec![sym("fit"), sym("fit")])),
            ],
        );
        fake.add(
            3,
            Some(2),
            &[
                ("geometry.size.width", n(100.0)),
                ("geometry.size.height", n(40.0)),
                ("content.text.value", text("Retained text")),
            ],
        );
        Marked { scene: Shared(Rc::new(RefCell::new(fake))), cache, clock: 0, changed: BTreeMap::new() }
    }

    fn set(&mut self, thing: ThingId, path: &'static str, value: Value) {
        self.scene.0.borrow_mut().set(thing, path, value);
        self.clock += 1;
        self.changed.insert(thing, self.clock);
    }
}

impl Scene for Marked {
    fn things(&mut self, out: &mut Vec<SceneThing>) {
        self.scene.things(out);
    }

    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value {
        self.scene.leaf(geometry, thing, leaf)
    }

    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool {
        self.scene.set_readout(geometry, thing, path, value)
    }

    fn layout_changed(&mut self, geometry: &Geometry<'_>) -> bool {
        self.scene.layout_changed(geometry)
    }

    fn mark(&self) -> Option<u64> {
        self.cache.then_some(self.clock)
    }

    fn unchanged_since(&self, thing: ThingId, mark: u64) -> bool {
        self.cache && self.changed.get(&thing).is_none_or(|&at| at <= mark)
    }
}

fn phase(pipeline: &mut Pipeline, scene: &mut Marked, view: &View) {
    let report = pipeline.layout_phase(scene, view, None, &mut |scene, pipeline| {
        for (thing, leaf, value) in pipeline.sync_writes() {
            scene.set(*thing, leaf.path(), value.clone());
        }
    });
    assert!(!report.overflowed);
}

fn equal(cached: &mut Pipeline, fresh: &mut Pipeline, scenes: &mut [Marked; 2], view: &View, t: f64) {
    let things: Vec<_> = cached.things().collect();
    assert_eq!(things, fresh.things().collect::<Vec<_>>());
    for thing in things {
        let c = cached.node_of(thing).unwrap();
        let f = fresh.node_of(thing).unwrap();
        assert_eq!(cached.tree().style(c), fresh.tree().style(f));
        assert_eq!(cached.layout().node(c), fresh.layout().node(f));
        for space in [Space::Local, Space::World, Space::Viewport] {
            assert_eq!(cached.geometry().bounds(thing, space), fresh.geometry().bounds(thing, space));
        }
        assert_eq!(cached.entry_of(thing).unwrap().facts, fresh.entry_of(thing).unwrap().facts);
    }
    assert_eq!(cached.draw(&mut scenes[0], view, t, None), fresh.draw(&mut scenes[1], view, t, None));
    assert_eq!(scenes[0].scene.0.borrow().readouts, scenes[1].scene.0.borrow().readouts);
}

#[test]
fn unchanged_layout_inputs_are_borrowed_through_pan_zoom_and_inherited_changes() {
    let mut scenes = [Marked::new(true), Marked::new(false)];
    let mut cached = Pipeline::new();
    let mut fresh = Pipeline::new();
    let view = View { viewport: LayoutSize::new(240.0, 160.0), density: 2.0, direction: Direction::Ltr };
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    equal(&mut cached, &mut fresh, &mut scenes, &view, 0.0);
    pipeline::take_read_copies();
    for step in 1..=6 {
        let zoom = 1.0 + f64::from(step) * 0.1;
        let offset = LayoutPoint::new(f64::from(step) * 7.5, f64::from(step % 2) * 13.25);
        for pipeline in [&mut cached, &mut fresh] {
            pipeline.scrolled(Scrolled { thing: 1, offset, zoom: Some(zoom), offset_one_way: false }, 1.0);
        }
        phase(&mut cached, &mut scenes[0], &view);
        phase(&mut fresh, &mut scenes[1], &view);
        equal(&mut cached, &mut fresh, &mut scenes, &view, f64::from(step));
        assert_eq!(pipeline::take_read_copies(), 0, "unchanged inputs were copied at step {step}");
    }
    for scene in &mut scenes {
        scene.set(2, "layout.flow.grid.columns", n(2.0));
        scene.set(3, "content.text.value", text("Changed text"));
        scene.set(1, "layout.direction", sym("rtl"));
        scene.set(1, "existence.enabled", Value::Boolean(false));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    equal(&mut cached, &mut fresh, &mut scenes, &view, 8.0);
    assert_eq!(cached.entry_of(3).unwrap().direction, Direction::Rtl);
    assert!(!cached.entry_of(3).unwrap().facts.active);
    assert_eq!(pipeline::take_read_copies(), 0);
}

#[test]
fn hidden_ancestors_defer_layout_inputs_and_reveal_current_rules() {
    let mut scenes = [Marked::new(true), Marked::new(false)];
    let reads: Vec<_> = (0..2).map(|_| Rc::new(std::cell::Cell::new(0))).collect();
    let width = Rc::new(std::cell::Cell::new(100.0));
    for (scene, reads) in scenes.iter_mut().zip(&reads) {
        let reads = reads.clone();
        let width = width.clone();
        scene.scene.0.borrow_mut().rule(
            3,
            "geometry.size.width",
            Box::new(move |_| {
                reads.set(reads.get() + 1);
                n(width.get())
            }),
        );
        scene.set(2, "existence.visible", Value::Boolean(false));
    }
    let mut cached = Pipeline::new();
    let mut fresh = Pipeline::new();
    let view = View { viewport: LayoutSize::new(240.0, 160.0), density: 1.0, direction: Direction::Ltr };
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    equal(&mut cached, &mut fresh, &mut scenes, &view, 0.0);
    assert!(reads.iter().all(|n| n.get() == 0), "an excluded subtree prepares no layout input");
    for scene in &mut scenes {
        scene.set(2, "existence.visible", Value::Boolean(true));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    equal(&mut cached, &mut fresh, &mut scenes, &view, 1.0);
    let measured = cached.geometry().bounds(3, Space::World).unwrap();
    assert_eq!(measured.width, 100.0);
    for scene in &mut scenes {
        scene.set(2, "existence.visible", Value::Boolean(false));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    let before: Vec<_> = reads.iter().map(|n| n.get()).collect();
    width.set(135.0);
    for scene in &mut scenes {
        scene.set(3, "layout.direction", sym("rtl"));
        scene.set(3, "layout.distribution.padding", n(7.0));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    equal(&mut cached, &mut fresh, &mut scenes, &view, 2.0);
    assert_eq!(reads.iter().map(|n| n.get()).collect::<Vec<_>>(), before);
    assert_eq!(cached.geometry().bounds(3, Space::World).unwrap(), measured);
    for scene in &mut scenes {
        scene.set(2, "existence.visible", Value::Boolean(true));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    equal(&mut cached, &mut fresh, &mut scenes, &view, 3.0);
    let node = cached.node_of(3).unwrap();
    assert_eq!(cached.layout().node(node).unwrap().frame.width, 135.0);
    assert_eq!(cached.entry_of(3).unwrap().direction, Direction::Rtl);
    assert!(reads.iter().zip(before).all(|(reads, old)| reads.get() > old));
}

#[test]
fn hidden_ancestors_defer_text_preparation_and_reveal_current_content() {
    let mut scenes = [Marked::new(true), Marked::new(false)];
    let reads: Vec<_> = (0..2).map(|_| Rc::new(std::cell::Cell::new(0))).collect();
    for (scene, reads) in scenes.iter_mut().zip(&reads) {
        let reads = reads.clone();
        scene.scene.0.borrow_mut().rule(
            3,
            "content.text.size",
            Box::new(move |_| {
                reads.set(reads.get() + 1);
                n(18.0)
            }),
        );
        scene.set(2, "existence.visible", Value::Boolean(false));
    }
    let mut cached = Pipeline::new();
    let mut fresh = Pipeline::new();
    let view = View { viewport: LayoutSize::new(240.0, 160.0), density: 1.0, direction: Direction::Ltr };
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    equal(&mut cached, &mut fresh, &mut scenes, &view, 0.0);
    assert_eq!(cached.things().collect::<Vec<_>>(), [1, 2, 3], "hidden things stay listed");
    assert!(reads.iter().all(|n| n.get() == 0), "hidden descendants prepare no text style");
    for scene in &mut scenes {
        scene.set(2, "existence.visible", Value::Boolean(true));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    equal(&mut cached, &mut fresh, &mut scenes, &view, 1.0);
    assert!(reads.iter().all(|n| n.get() > 0));
    let measured = scenes[0].scene.0.borrow().readout(3, "content.text.metrics");
    for scene in &mut scenes {
        scene.set(2, "existence.visible", Value::Boolean(false));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    let before: Vec<_> = reads.iter().map(|n| n.get()).collect();
    for scene in &mut scenes {
        scene.set(3, "content.text.value", text("Updated while hidden"));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    equal(&mut cached, &mut fresh, &mut scenes, &view, 2.0);
    assert_eq!(reads.iter().map(|n| n.get()).collect::<Vec<_>>(), before);
    assert_eq!(scenes[0].scene.0.borrow().readout(3, "content.text.metrics"), measured);
    for scene in &mut scenes {
        scene.set(2, "existence.visible", Value::Boolean(true));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    equal(&mut cached, &mut fresh, &mut scenes, &view, 3.0);
    assert!(cached.entry_of(3).unwrap().text.is_some(), "reveal refreshes the retained input");
}

#[test]
fn hidden_text_values() {
    fn same(cached: &mut Pipeline, fresh: &mut Pipeline, scenes: &mut [Marked; 2], view: &View, t: f64) {
        let things: Vec<_> = cached.things().collect();
        assert_eq!(things, fresh.things().collect::<Vec<_>>());
        for thing in things {
            let c = cached.node_of(thing).unwrap();
            let f = fresh.node_of(thing).unwrap();
            assert_eq!(cached.tree().style(c), fresh.tree().style(f));
            let c = cached.layout().node(c).unwrap();
            let f = fresh.layout().node(f).unwrap();
            // Measurement revisions count invalidations, not settled output.
            assert_eq!(
                (
                    c.seen,
                    c.frame,
                    c.content_box,
                    c.transform,
                    &c.scroll,
                    c.culled,
                    c.measured,
                    c.sticky_stuck,
                ),
                (
                    f.seen,
                    f.frame,
                    f.content_box,
                    f.transform,
                    &f.scroll,
                    f.culled,
                    f.measured,
                    f.sticky_stuck,
                )
            );
            for space in [Space::Local, Space::World, Space::Viewport] {
                assert_eq!(cached.geometry().bounds(thing, space), fresh.geometry().bounds(thing, space));
            }
            assert_eq!(cached.entry_of(thing).unwrap().facts, fresh.entry_of(thing).unwrap().facts);
        }
        assert_eq!(cached.draw(&mut scenes[0], view, t, None), fresh.draw(&mut scenes[1], view, t, None));
        assert_eq!(scenes[0].scene.0.borrow().readouts, scenes[1].scene.0.borrow().readouts);
    }

    let mut scenes = [Marked::new(true), Marked::new(false)];
    let reads: Vec<_> = (0..2).map(|_| Rc::new(std::cell::Cell::new(0))).collect();
    let values = Rc::new(RefCell::new([text(""), text(""), text("Placeholder")]));
    for (scene, reads) in scenes.iter_mut().zip(&reads) {
        scene.scene.0.borrow_mut().add(4, Some(2), &[]);
        scene.scene.0.borrow_mut().add(5, Some(2), &[("input.type", sym("line"))]);
        for (thing, path, index) in
            [(4, "content.text.value", 0), (5, "input.value", 1), (5, "input.placeholder", 2)]
        {
            let reads = reads.clone();
            let values = values.clone();
            scene.scene.0.borrow_mut().rule(
                thing,
                path,
                Box::new(move |_| {
                    reads.set(reads.get() + 1);
                    values.borrow()[index].clone()
                }),
            );
        }
        scene.set(2, "existence.visible", Value::Boolean(false));
    }
    let mut cached = Pipeline::new();
    let mut fresh = Pipeline::new();
    let view = View { viewport: LayoutSize::new(240.0, 160.0), density: 1.0, direction: Direction::Ltr };
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    same(&mut cached, &mut fresh, &mut scenes, &view, 0.0);
    assert!(reads.iter().all(|reads| reads.get() == 0), "excluded text values are not read");
    values.borrow_mut()[0] = text("New text");
    values.borrow_mut()[2] = text("Current placeholder");
    for scene in &mut scenes {
        scene.set(2, "existence.visible", Value::Boolean(true));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    same(&mut cached, &mut fresh, &mut scenes, &view, 1.0);
    assert!(cached.entry_of(4).unwrap().text.is_some(), "a newly shown thing acquires its text");
    assert!(cached.entry_of(5).unwrap().text.unwrap().placeholder);
    assert!(reads.iter().all(|reads| reads.get() > 0));

    for scene in &mut scenes {
        scene.set(2, "existence.visible", Value::Boolean(false));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    same(&mut cached, &mut fresh, &mut scenes, &view, 2.0);
    let before: Vec<_> = reads.iter().map(|reads| reads.get()).collect();
    values.borrow_mut()[0] = text("");
    values.borrow_mut()[1] = text("Current input");
    for scene in &mut scenes {
        scene.set(4, "content.text.value", text(""));
        scene.set(5, "input.value", text("Current input"));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    same(&mut cached, &mut fresh, &mut scenes, &view, 3.0);
    assert_eq!(reads.iter().map(|reads| reads.get()).collect::<Vec<_>>(), before);
    for scene in &mut scenes {
        scene.set(2, "existence.visible", Value::Boolean(true));
    }
    phase(&mut cached, &mut scenes[0], &view);
    phase(&mut fresh, &mut scenes[1], &view);
    same(&mut cached, &mut fresh, &mut scenes, &view, 4.0);
    assert!(cached.entry_of(4).unwrap().text.is_none());
    assert!(!cached.entry_of(5).unwrap().text.unwrap().placeholder);
}

// The reference keeps the same leaf retention but rebuilds topology on every
// layout pass, including passes triggered by readout and scroll synchronization.
fn topology_phase(
    pipeline: &mut Pipeline,
    scene: &mut Marked,
    view: &View,
    editing: Option<&crate::engine::draw::Editing>,
    rebuild: bool,
) {
    pipeline::force_topology_rebuild(rebuild);
    let report = pipeline.layout_phase(scene, view, editing, &mut |scene, pipeline| {
        for (thing, leaf, value) in pipeline.sync_writes() {
            scene.set(*thing, leaf.path(), value.clone());
        }
    });
    pipeline::force_topology_rebuild(false);
    assert!(!report.overflowed);
}

#[test]
fn identical_scene_lists_keep_topology_with_current_frame_facts_and_readouts() {
    let mut scenes = [Marked::new(true), Marked::new(true)];
    for scene in &mut scenes {
        scene.set(3, "input.type", sym("line"));
        scene.set(3, "input.value", text("authored"));
        scene.scene.0.borrow_mut().add(
            4,
            Some(2),
            &[
                ("geometry.size.width", n(50.0)),
                ("geometry.size.height", n(20.0)),
                ("appearance.fill.color", hex(0xF24822)),
            ],
        );
    }
    let mut cached = Pipeline::new();
    let mut rebuilt = Pipeline::new();
    let view = View { viewport: LayoutSize::new(240.0, 160.0), density: 2.0, direction: Direction::Ltr };
    topology_phase(&mut cached, &mut scenes[0], &view, None, false);
    topology_phase(&mut rebuilt, &mut scenes[1], &view, None, true);
    equal(&mut cached, &mut rebuilt, &mut scenes, &view, 0.0);
    for step in 1..=3 {
        for pipeline in [&mut cached, &mut rebuilt] {
            pipeline.scrolled(
                Scrolled {
                    thing: 1,
                    offset: LayoutPoint::new(f64::from(step) * 7.25, -3.5),
                    zoom: Some(1.0 + f64::from(step) * 0.1),
                    offset_one_way: false,
                },
                1.0,
            );
        }
        pipeline::take_topology_map_work();
        topology_phase(&mut cached, &mut scenes[0], &view, None, false);
        assert_eq!(pipeline::take_topology_map_work(), 0, "stable ordered listing rebuilt its maps");
        topology_phase(&mut rebuilt, &mut scenes[1], &view, None, true);
        assert!(pipeline::take_topology_map_work() > 0, "reference did not rebuild its maps");
        equal(&mut cached, &mut rebuilt, &mut scenes, &view, f64::from(step));
        assert_eq!(cached.hits, rebuilt.hits);
    }
    for (step, changed_view) in [
        View { viewport: LayoutSize::new(300.0, 180.0), ..view },
        View { density: 1.0, ..view },
        View { direction: Direction::Rtl, ..view },
    ]
    .iter()
    .enumerate()
    {
        pipeline::take_topology_map_work();
        topology_phase(&mut cached, &mut scenes[0], changed_view, None, false);
        assert_eq!(pipeline::take_topology_map_work(), 0, "view changes rebuilt topology");
        topology_phase(&mut rebuilt, &mut scenes[1], changed_view, None, true);
        equal(&mut cached, &mut rebuilt, &mut scenes, changed_view, 3.25 + step as f64 * 0.25);
        assert_eq!(cached.hits, rebuilt.hits);
    }
    for scene in &mut scenes {
        scene.set(1, "layout.direction", sym("rtl"));
        scene.set(1, "existence.enabled", Value::Boolean(false));
        scene.set(2, "existence.visible", Value::Boolean(false));
        scene.set(3, "input.value", text("changed while hidden"));
    }
    for reveal in [false, true] {
        if reveal {
            for scene in &mut scenes {
                scene.set(2, "existence.visible", Value::Boolean(true));
            }
        }
        pipeline::take_topology_map_work();
        topology_phase(&mut cached, &mut scenes[0], &view, None, false);
        assert_eq!(pipeline::take_topology_map_work(), 0);
        topology_phase(&mut rebuilt, &mut scenes[1], &view, None, true);
        equal(&mut cached, &mut rebuilt, &mut scenes, &view, 4.0);
        assert_eq!(cached.hits, rebuilt.hits);
    }
    let editing = crate::engine::draw::Editing {
        thing: 3,
        display: "edited".into(),
        selection: (0, 3),
        caret: 3,
        caret_lit: true,
        touch_handles: false,
        selection_handle_drag: false,
        preedit: Some((3, 6)),
        scroll: crate::paint::Point64::default(),
    };
    pipeline::take_topology_map_work();
    topology_phase(&mut cached, &mut scenes[0], &view, Some(&editing), false);
    assert_eq!(pipeline::take_topology_map_work(), 0);
    topology_phase(&mut rebuilt, &mut scenes[1], &view, Some(&editing), true);
    equal(&mut cached, &mut rebuilt, &mut scenes, &view, 5.0);
    assert_eq!(
        cached.draw(&mut scenes[0], &view, 5.0, Some(&editing)),
        rebuilt.draw(&mut scenes[1], &view, 5.0, Some(&editing))
    );
    assert_eq!(cached.hits, rebuilt.hits);

    let suspended: Vec<_> =
        scenes.iter().map(|scene| std::mem::take(&mut scene.scene.0.borrow_mut().things)).collect();
    topology_phase(&mut cached, &mut scenes[0], &view, None, false);
    topology_phase(&mut rebuilt, &mut scenes[1], &view, None, true);
    equal(&mut cached, &mut rebuilt, &mut scenes, &view, 5.25);
    assert_eq!(cached.things().count(), 0);
    assert_eq!(cached.hits, rebuilt.hits);
    for (scene, things) in scenes.iter_mut().zip(suspended) {
        scene.scene.0.borrow_mut().things = things;
    }
    topology_phase(&mut cached, &mut scenes[0], &view, None, false);
    topology_phase(&mut rebuilt, &mut scenes[1], &view, None, true);
    equal(&mut cached, &mut rebuilt, &mut scenes, &view, 5.5);
    assert_eq!(cached.things().count(), 4);
    assert_eq!(cached.hits, rebuilt.hits);
    pipeline::take_topology_map_work();
    topology_phase(&mut cached, &mut scenes[0], &view, None, false);
    assert_eq!(pipeline::take_topology_map_work(), 0, "restored listing did not become reusable");

    // Every field and the complete ordering of SceneThing participates in
    // validation. A rebuilt reference retains exactly the same leaf inputs.
    for change in 0..7 {
        for scene in &mut scenes {
            let mut fake = scene.scene.0.borrow_mut();
            match change {
                0 => fake.each(4, 7),
                1 => fake.things.swap(2, 3),
                2 => fake.things.iter_mut().find(|t| t.id == 4).unwrap().parent = Some(1),
                3 => fake.remove(3),
                4 => fake.add(30, Some(2), &[("geometry.size.width", n(75.0))]),
                5 => fake.add(9, Some(999), &[]),
                6 => fake.add(4, Some(1), &[]),
                _ => unreachable!(),
            }
            drop(fake);
            scene.set(4, "geometry.size.width", n(60.0 + f64::from(change)));
        }
        pipeline::take_topology_map_work();
        topology_phase(&mut cached, &mut scenes[0], &view, None, false);
        assert!(pipeline::take_topology_map_work() > 0, "changed or invalid list reused topology");
        topology_phase(&mut rebuilt, &mut scenes[1], &view, None, true);
        equal(&mut cached, &mut rebuilt, &mut scenes, &view, 6.0 + f64::from(change));
        assert_eq!(cached.hits, rebuilt.hits);
        assert_eq!(cached.parents, rebuilt.parents);
    }
    // Invalid listings remain uncached even when repeated.
    pipeline::take_topology_map_work();
    topology_phase(&mut cached, &mut scenes[0], &view, None, false);
    assert!(pipeline::take_topology_map_work() > 0);
    for scene in &mut scenes {
        let mut fake = scene.scene.0.borrow_mut();
        fake.remove(9);
        fake.remove(4);
        fake.add(4, Some(1), &[]);
        for depth in 1..=crate::runtime::THING_DEPTH + 2 {
            let id = 1000 + depth as u64;
            let parent = if depth == 1 { 1 } else { id - 1 };
            fake.add(id, Some(parent), &[("geometry.size.width", n(1.0)), ("geometry.size.height", n(1.0))]);
        }
    }
    topology_phase(&mut cached, &mut scenes[0], &view, None, false);
    topology_phase(&mut rebuilt, &mut scenes[1], &view, None, true);
    equal(&mut cached, &mut rebuilt, &mut scenes, &view, 14.0);
    assert_eq!(cached.hits, rebuilt.hits);
    assert_eq!(cached.take_refused(), [1000 + crate::runtime::THING_DEPTH as u64 + 1]);
    assert_eq!(rebuilt.take_refused(), [1000 + crate::runtime::THING_DEPTH as u64 + 1]);
    pipeline::take_topology_map_work();
    topology_phase(&mut cached, &mut scenes[0], &view, None, false);
    assert!(pipeline::take_topology_map_work() > 0, "depth refusals must leave the plan unset");
    topology_phase(&mut rebuilt, &mut scenes[1], &view, None, true);
    equal(&mut cached, &mut rebuilt, &mut scenes, &view, 15.0);
    assert!(cached.take_refused().is_empty());
    assert!(rebuilt.take_refused().is_empty());
}
