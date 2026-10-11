//! Fixed scene inputs leave retained consumers, while reactive results stay live.

use super::*;
use crate::engine::pipeline::View;
use crate::layout::{Direction, Size as LayoutSize};
use crate::runtime::{
    Event as RuntimeEvent, LaunchOptions, NoHost, Payload as RuntimePayload, Runtime, TaskKind,
};

/// The same runtime with no freshness proof: every layout reads its inputs.
struct Fresh(running::Running);

impl Scene for Fresh {
    fn thing_id(&self, thing: crate::value::ThingRef) -> Option<ThingId> {
        self.0.thing_id(thing)
    }

    fn things(&mut self, out: &mut Vec<SceneThing>) {
        self.0.things(out);
    }

    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value {
        self.0.leaf(geometry, thing, leaf)
    }

    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool {
        self.0.set_readout(geometry, thing, path, value)
    }

    fn layout_changed(&mut self, geometry: &Geometry<'_>) -> bool {
        self.0.layout_changed(geometry)
    }

    fn assigned(&self, thing: ThingId, prefix: &str) -> Option<Vec<Leaf>> {
        self.0.assigned(thing, prefix)
    }

    fn bind_source(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> BindSource {
        self.0.bind_source(geometry, thing, leaf)
    }
}

fn fire(scene: &mut running::Running, path: &str, time: f64) {
    let root = scene.runtime().find("screens/app.dsn#app").unwrap();
    scene.runtime_mut().dispatch_event(
        &mut NoHost,
        TaskKind::Input { activation: true },
        time,
        root,
        &RuntimeEvent::ontology(path).unwrap(),
        &RuntimePayload::none(),
    );
}

fn id(scene: &running::Running, path: &str) -> ThingId {
    scene.id_of(scene.runtime().find(&format!("screens/app.dsn#app/{path}")).unwrap()).unwrap()
}

fn same(
    cached: &mut Pipeline,
    fresh: &mut Pipeline,
    a: &mut running::Running,
    b: &mut Fresh,
    view: &View,
    t: f64,
) {
    let things: Vec<_> = cached.things().collect();
    assert_eq!(things, fresh.things().collect::<Vec<_>>());
    for thing in things {
        let c = cached.node_of(thing).unwrap();
        let f = fresh.node_of(thing).unwrap();
        assert_eq!(cached.tree().style(c), fresh.tree().style(f));
        for space in [Space::Local, Space::World, Space::Viewport] {
            assert_eq!(cached.geometry().bounds(thing, space), fresh.geometry().bounds(thing, space));
        }
        assert_eq!(cached.entry_of(thing).unwrap().facts, fresh.entry_of(thing).unwrap().facts);
        let a_layout = cached.layout().node(c).unwrap();
        let b_layout = fresh.layout().node(f).unwrap();
        assert_eq!(a_layout.frame, b_layout.frame);
        assert_eq!(a_layout.content_box, b_layout.content_box);
        assert_eq!(a_layout.culled, b_layout.culled);
        assert_eq!(a_layout.sticky_stuck, b_layout.sticky_stuck);
    }
    // Exact renderer inputs and hit geometry are observable, unlike layout revisions.
    assert_eq!(cached.draw(a, view, t, None), fresh.draw(b, view, t, None));
    assert_eq!(cached.hits, fresh.hits);
    assert_eq!(cached.painted, fresh.painted);
    let root_a = a.runtime().find("screens/app.dsn#app").unwrap();
    let root_b = b.0.runtime().find("screens/app.dsn#app").unwrap();
    for name in ["width", "maybe", "value", "spread", "shown", "mounted", "calls"] {
        assert_eq!(
            a.runtime_mut().state(&mut NoHost, root_a, name),
            b.0.runtime_mut().state(&mut NoHost, root_b, name)
        );
    }
    let diagnostics = a.runtime_mut().take_diagnostics();
    assert_eq!(diagnostics, b.0.runtime_mut().take_diagnostics());
    assert_eq!(
        diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        if t == 2.0 { vec!["R7006"] } else { vec![] }
    );
}

fn phase<P: Scene + ?Sized>(pipeline: &mut Pipeline, scene: &mut P, view: &View) {
    pipeline.invalidate();
    let report = pipeline.layout_phase(scene, view, None, &mut |_, pipeline| {
        assert!(pipeline.sync_writes().is_empty(), "the fixture has no engine-held scroller");
    });
    assert!(!report.overflowed);
}

#[test]
fn cold_scene_reads_classify_fixed_inputs_once() {
    let source = r#"
thing app
  structure.screen: true
  geometry.size.width: 200
  geometry.size.height: 100
  state.local: { $width: number = 40 }
  interaction.pointer.click: set $width = 80

  thing fixed
    geometry.size.width: 20
    geometry.size.height: 20
    appearance.fill.color: #224466

  thing dynamic
    geometry.size.width: $width
    geometry.size.height: 20
"#;
    let package =
        crate::compile::tests::package_of(&[("package.dsn", package::MANIFEST), ("screens/app.dsn", source)]);
    let mut scene = running::Running::new(&package).unwrap();
    scene.runtime_mut().launch(&mut NoHost, LaunchOptions::headless(7, 1.0));
    let mut pipeline = Pipeline::new();
    let view = View { viewport: LayoutSize::new(200.0, 100.0), density: 1.0, direction: Direction::Ltr };
    Runtime::take_discarded_reads();
    phase(&mut pipeline, &mut scene, &view);
    assert_eq!(Runtime::take_discarded_reads(), 0, "fixed reads were classified again after resolution");
    let dynamic = id(&scene, "dynamic");
    assert_eq!(pipeline.geometry().bounds(dynamic, Space::Local).unwrap().width, 40.0);
    fire(&mut scene, "interaction.pointer.click", 3.0);
    phase(&mut pipeline, &mut scene, &view);
    assert_eq!(pipeline.geometry().bounds(dynamic, Space::Local).unwrap().width, 80.0);
    assert!(scene.runtime_mut().take_diagnostics().is_empty());
}

#[test]
fn fixed_reads_leave_consumer_guards() {
    let source = r#"thing app
  geometry.size.width: 240
  geometry.size.height: 200
  layout.flow: vertical
  interaction.focus.focusable: true
  accessibility.label: "Controls"
  state.local: { $width: any = "bad", $maybe: number?, $value = "old", $spread: map<any> = { geometry.size.width: 70 }, $shown = true, $mounted = true, $calls = 0 }
  logic.when($width, changes): increment $calls
  interaction.pointer.click: [set $width = 90, set $maybe = 45, set $value = "new", set $spread = { geometry.size.width: 75 }, set $shown = true]
  interaction.pointer.context: [set $width = "bad", set $maybe = none, set $shown = false]
  interaction.pointer.double-click: set $mounted = not $mounted

  thing fixed
    geometry.size.width: 40
    geometry.size.height: 20
    layout.distribution.padding: 2
    appearance.fill.color: #224466
    content.text.value: "fixed"
    content.text.size: 12

  thing group
    existence.visible: $shown
    layout.flow: vertical

    thing dynamic
      geometry.size.width: $width
      geometry.size.height: 20

    thing optional
      geometry.size.width: $maybe
      geometry.size.height: 20

  thing field
    geometry.size.width: 150
    geometry.size.height: 24
    input.type: line
    input.value: $value
    accessibility.label: "Bound value"

  thing free
    geometry.size.width: 150
    geometry.size.height: 24
    input.type: line
    accessibility.label: "Held value"

  thing spread
    structure.spread: $spread
    geometry.size.height: 20

  thing remounted
    existence.mounted: $mounted
    geometry.size.width: 30
    geometry.size.height: 20
"#;
    let package =
        crate::compile::tests::package_of(&[("package.dsn", package::MANIFEST), ("screens/app.dsn", source)]);
    let errors: Vec<_> =
        crate::check::check_package(&package).into_iter().filter(Diagnostic::is_error).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut a = running::Running::new(&package).unwrap();
    let mut b = Fresh(running::Running::new(&package).unwrap());
    for scene in [&mut a, &mut b.0] {
        scene.runtime_mut().launch(&mut NoHost, LaunchOptions::headless(7, 1.0));
        assert!(scene.runtime_mut().take_diagnostics().is_empty());
    }
    let mut cached = Pipeline::new();
    let mut fresh = Pipeline::new();
    let mut view = View { viewport: LayoutSize::new(240.0, 200.0), density: 1.0, direction: Direction::Ltr };
    phase(&mut cached, &mut a, &view);
    phase(&mut fresh, &mut b, &view);
    same(&mut cached, &mut fresh, &mut a, &mut b, &view, 2.0);
    let original = id(&a, "remounted");
    let old_ref = a.ref_of(original).unwrap();
    let old_mark = a.runtime().mark();
    assert!(a.runtime().read_leaves_unchanged_since(old_ref, &[], old_mark));
    let mut work = Vec::new();
    let mut slots = Vec::new();
    for step in 0..7 {
        let t = 3.0 + f64::from(step);
        for scene in [&mut a, &mut b.0] {
            match step {
                1 | 4 => fire(scene, "interaction.pointer.click", t),
                3 => fire(scene, "interaction.pointer.context", t),
                5 | 6 => fire(scene, "interaction.pointer.double-click", t),
                2 => {
                    let free = scene.runtime().find("screens/app.dsn#app/free").unwrap();
                    scene.runtime_mut().begin_task(&mut NoHost, TaskKind::Input { activation: true }, t);
                    assert_eq!(
                        scene.runtime_mut().builtin_write(
                            &mut NoHost,
                            free,
                            crate::leaf!("input.value"),
                            Value::text("typed")
                        ),
                        Ok(true)
                    );
                    scene.runtime_mut().end_task(&mut NoHost);
                }
                _ => {}
            }
        }
        if step == 5 {
            assert!(
                !a.runtime().read_leaves_unchanged_since(old_ref, &[], old_mark),
                "empty fixed consumers still validate mounting"
            );
        }
        view.direction = if step % 2 == 0 { Direction::Ltr } else { Direction::Rtl };
        view.density = 1.0 + f64::from(step % 3) * 0.25;
        Runtime::take_fixed_checks();
        Runtime::take_read_slot_checks();
        phase(&mut cached, &mut a, &view);
        slots.push(Runtime::take_read_slot_checks());
        work.push(Runtime::take_fixed_checks());
        phase(&mut fresh, &mut b, &view);
        same(&mut cached, &mut fresh, &mut a, &mut b, &view, t);
        assert_eq!(cached.geometry().bounds(id(&a, "fixed"), Space::Local).unwrap().width, 40.0);
        if matches!(step, 1 | 2 | 4 | 5 | 6) {
            assert_eq!(cached.geometry().bounds(id(&a, "group/dynamic"), Space::Local).unwrap().width, 90.0);
            assert_eq!(cached.geometry().bounds(id(&a, "group/optional"), Space::Local).unwrap().width, 45.0);
            assert_eq!(cached.geometry().bounds(id(&a, "spread"), Space::Local).unwrap().width, 75.0);
            assert_eq!(
                a.leaf(&cached.geometry(), id(&a, "field"), crate::leaf!("input.value")),
                Value::text("new")
            );
        }
        if step >= 2 {
            assert_eq!(
                a.leaf(&cached.geometry(), id(&a, "free"), crate::leaf!("input.value")),
                Value::text("typed")
            );
        }
        let root = a.runtime().find("screens/app.dsn#app").unwrap();
        let calls = match step {
            0 => 0.0,
            1 | 2 => 1.0,
            3 => 2.0,
            _ => 3.0,
        };
        assert_eq!(
            a.runtime_mut().state(&mut NoHost, root, "calls"),
            Some(Value::Number(calls)),
            "watchers settle each authored write"
        );
        if step == 6 {
            assert_ne!(id(&a, "remounted"), original);
            assert!(!a.runtime().read_leaves_unchanged_since(old_ref, &[], old_mark));
        }
    }
    assert_eq!(
        work.iter().sum::<usize>(),
        0,
        "retained consumers repeatedly classified fixed inputs: {work:?}"
    );
    assert_eq!(slots[0], 0, "unchanged retained inputs resolved schema slots again: {slots:?}");
}
