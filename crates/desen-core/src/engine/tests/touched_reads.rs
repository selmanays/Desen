//! Retained layout reads are checked only for the things whose handles the
//! scene reports as touched; the results equal a pipeline that checks all.

use super::*;
use crate::engine::pipeline::View;
use crate::layout::{Direction, Size as LayoutSize};
use crate::runtime::{
    Event as RuntimeEvent, LaunchOptions, NoHost, Payload as RuntimePayload, Runtime, TaskKind,
};

/// The same runtime without touched reports: every retained read is checked.
struct Unreported(running::Running);

impl Scene for Unreported {
    fn thing_id(&self, thing: crate::value::ThingRef) -> Option<ThingId> {
        self.0.thing_id(thing)
    }

    fn things(&mut self, out: &mut Vec<SceneThing>) {
        self.0.things(out);
    }

    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value {
        self.0.leaf(geometry, thing, leaf)
    }

    fn read_leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> (Value, bool) {
        self.0.read_leaf(geometry, thing, leaf)
    }

    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool {
        self.0.set_readout(geometry, thing, path, value)
    }

    fn layout_changed(&mut self, geometry: &Geometry<'_>) -> bool {
        self.0.layout_changed(geometry)
    }

    fn version(&self) -> Option<u64> {
        self.0.version()
    }

    fn mark(&self) -> Option<u64> {
        self.0.mark()
    }

    fn unchanged_since(&self, thing: ThingId, mark: u64) -> bool {
        self.0.unchanged_since(thing, mark)
    }

    fn unchanged_leaves_since(&self, thing: ThingId, leaves: &[Leaf], mark: u64) -> bool {
        self.0.unchanged_leaves_since(thing, leaves, mark)
    }

    fn resolve_read_leaves(
        &mut self,
        thing: ThingId,
        leaves: &[Leaf],
    ) -> Option<crate::runtime::ResolvedReads> {
        self.0.resolve_read_leaves(thing, leaves)
    }

    fn resolved_reads_unchanged_since(
        &self,
        thing: ThingId,
        reads: &crate::runtime::ResolvedReads,
        mark: u64,
    ) -> bool {
        self.0.resolved_reads_unchanged_since(thing, reads, mark)
    }

    fn assigned(&self, thing: ThingId, prefix: &str) -> Option<Vec<Leaf>> {
        self.0.assigned(thing, prefix)
    }

    fn retain_read_leaves(&self, thing: ThingId, leaves: &mut Vec<Leaf>) {
        self.0.retain_read_leaves(thing, leaves);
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

fn launched(source: &str) -> running::Running {
    let package =
        crate::compile::tests::package_of(&[("package.dsn", package::MANIFEST), ("screens/app.dsn", source)]);
    let errors: Vec<_> =
        crate::check::check_package(&package).into_iter().filter(Diagnostic::is_error).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut scene = running::Running::new(&package).unwrap();
    scene.runtime_mut().launch(&mut NoHost, LaunchOptions::headless(7, 1.0));
    assert!(scene.runtime_mut().take_diagnostics().is_empty());
    scene
}

fn phase<P: Scene + ?Sized>(pipeline: &mut Pipeline, scene: &mut P, view: &View) {
    let report = pipeline.layout_phase(scene, view, None, &mut |_, _| {});
    assert!(!report.overflowed);
}

/// The things a layout over an unchanged scene reads again.
fn quiet<P: Scene + ?Sized>(pipeline: &mut Pipeline, scene: &mut P, view: &View) -> usize {
    pipeline.invalidate();
    Pipeline::take_row_reads();
    phase(pipeline, scene, view);
    Pipeline::take_row_reads()
}

fn same(
    reported: &mut Pipeline,
    checked: &mut Pipeline,
    a: &mut running::Running,
    b: &mut Unreported,
    view: &View,
) {
    let things: Vec<_> = reported.things().collect();
    assert_eq!(things, checked.things().collect::<Vec<_>>());
    for thing in things {
        let r = reported.node_of(thing).unwrap();
        let c = checked.node_of(thing).unwrap();
        assert_eq!(reported.tree().style(r), checked.tree().style(c));
        assert_eq!(reported.entry_of(thing).unwrap().facts, checked.entry_of(thing).unwrap().facts);
        for space in [Space::Local, Space::World, Space::Viewport] {
            assert_eq!(reported.geometry().bounds(thing, space), checked.geometry().bounds(thing, space));
        }
    }
    assert_eq!(reported.draw(a, view, 9.0, None), checked.draw(b, view, 9.0, None));
    assert_eq!(reported.hits, checked.hits);
    assert_eq!(reported.painted, checked.painted);
    assert_eq!(a.runtime_mut().take_diagnostics(), b.0.runtime_mut().take_diagnostics());
}

const ROWS: &str = "[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]";

#[test]
fn only_touched_reads_are_checked_and_every_result_stays() {
    let source = format!(
        r#"
thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 900
  layout.flow: vertical
  state.local: {{ $items: list<number> = {ROWS}, $picked = 0, $other = 10, $shown = true, $mounted = true }}
  state.derived: {{ $same = $other >= 0 ? 4 : 4 }}
  interaction.pointer.click: set $picked = $picked + 1
  interaction.pointer.context: set $other = $other + 1
  interaction.pointer.double-click: [set $other = $other, set $shown = not $shown]
  interaction.pointer.press: set $items = count($items) > 12 ? [3, 1, 7] : {ROWS}
  interaction.pointer.release: set $mounted = not $mounted

  thing picked
    geometry.size.width: $picked + 10
    geometry.size.height: 12
    content.text.value: "picked {{$picked}}"

  thing group
    existence.visible: $shown
    layout.flow: vertical

    thing row
      structure.each: $items as $item
      geometry.size.width: $other + $item
      geometry.size.height: 10 + $same
      appearance.fill.color: #336699

  thing remounted
    existence.mounted: $mounted
    geometry.size.width: 30
    geometry.size.height: $same
"#
    );
    let mut a = launched(&source);
    let mut b = Unreported(launched(&source));
    let mut reported = Pipeline::new();
    let mut checked = Pipeline::new();
    let view = View { viewport: LayoutSize::new(400.0, 900.0), density: 1.0, direction: Direction::Ltr };
    phase(&mut reported, &mut a, &view);
    phase(&mut checked, &mut b, &view);
    same(&mut reported, &mut checked, &mut a, &mut b, &view);
    let events = [
        "interaction.pointer.click",
        "interaction.pointer.context",
        "interaction.pointer.double-click",
        "interaction.pointer.click",
        "interaction.pointer.press",
        "interaction.pointer.release",
        "interaction.pointer.double-click",
        "interaction.pointer.click",
        "interaction.pointer.context",
        "interaction.pointer.press",
        "interaction.pointer.release",
        "interaction.pointer.click",
    ];
    let mut checks = Vec::new();
    for (step, event) in events.into_iter().enumerate() {
        let t = 3.0 + step as f64;
        fire(&mut a, event, t);
        fire(&mut b.0, event, t);
        Runtime::take_resolved_checks();
        phase(&mut reported, &mut a, &view);
        if event == "interaction.pointer.click" {
            checks.push(Runtime::take_resolved_checks());
        }
        phase(&mut checked, &mut b, &view);
        same(&mut reported, &mut checked, &mut a, &mut b, &view);
    }
    let picked = a.id_of(a.runtime().find("screens/app.dsn#app/picked").unwrap()).unwrap();
    assert_eq!(reported.geometry().bounds(picked, Space::Local).unwrap().width, 14.0);
    // A click changes only `picked`: the rows and the rest keep their
    // retained reads without a check of their handles.
    assert!(checks.iter().all(|&n| n <= 2), "retained reads checked per click: {checks:?}");
}

/// Passes over an unchanged listing read only what may differ: inherited
/// direction, effective visibility and enablement still reach every
/// descendant, and a new view reads everything again.
#[test]
fn passes_over_an_unchanged_listing_keep_every_result() {
    let source = r#"
thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 600
  layout.flow: vertical
  state.local: { $rtl = false, $on = true, $shown = true, $width = 30 }
  interaction.pointer.click: set $rtl = not $rtl
  interaction.pointer.context: set $on = not $on
  interaction.pointer.double-click: set $shown = not $shown
  interaction.pointer.press: set $width = $width + 7

  thing outer
    layout.direction: $rtl ? rtl : ltr
    existence.enabled: $on
    layout.flow: horizontal
    geometry.size.width: 300
    geometry.size.height: 200

    thing middle
      existence.visible: $shown
      layout.flow: horizontal

      thing leaf
        geometry.size.width: $width
        geometry.size.height: 20
        input.type: line
        accessibility.label: "Leaf"

      thing other
        geometry.size.width: 20
        geometry.size.height: 20
        content.text.value: "other"

  thing after
    geometry.size.width: 50
    geometry.size.height: 10
"#;
    let mut a = launched(source);
    let mut b = Unreported(launched(source));
    let mut reported = Pipeline::new();
    let mut checked = Pipeline::new();
    let mut view = View { viewport: LayoutSize::new(400.0, 600.0), density: 1.0, direction: Direction::Ltr };
    phase(&mut reported, &mut a, &view);
    phase(&mut checked, &mut b, &view);
    same(&mut reported, &mut checked, &mut a, &mut b, &view);
    let events = [
        Some("interaction.pointer.click"),
        Some("interaction.pointer.context"),
        Some("interaction.pointer.double-click"),
        Some("interaction.pointer.press"),
        None,
        Some("interaction.pointer.double-click"),
        Some("interaction.pointer.context"),
        None,
        Some("interaction.pointer.click"),
        Some("interaction.pointer.press"),
    ];
    for (step, event) in events.into_iter().enumerate() {
        let t = 3.0 + step as f64;
        match event {
            Some(event) => {
                fire(&mut a, event, t);
                fire(&mut b.0, event, t);
            }
            // The engine invalidates layout on a new view, as here.
            None => {
                view.direction =
                    if view.direction == Direction::Ltr { Direction::Rtl } else { Direction::Ltr };
                view.density += 0.5;
                reported.invalidate();
                checked.invalidate();
            }
        }
        phase(&mut reported, &mut a, &view);
        phase(&mut checked, &mut b, &view);
        same(&mut reported, &mut checked, &mut a, &mut b, &view);
        // A second layout over the same scene reads no thing again.
        assert_eq!(quiet(&mut reported, &mut a, &view), 0, "step {step}: a quiet layout reads again");
        checked.invalidate();
        phase(&mut checked, &mut b, &view);
        same(&mut reported, &mut checked, &mut a, &mut b, &view);
    }
}

/// A thing whose text goes away lets its measured paragraph go in a pass
/// over the same listing, as a full pass does.
#[test]
fn emptied_text_lets_its_paragraph_go() {
    let source = r#"
thing app
  structure.screen: true
  geometry.size.width: 200
  geometry.size.height: 100
  layout.flow: vertical
  state.local: { $text = "old" }
  interaction.pointer.click: set $text = $text == "" ? "old" : ""

  thing label
    content.text.value: $text

  thing other
    content.text.value: "other"
"#;
    let mut a = launched(source);
    let mut b = Unreported(launched(source));
    let mut reported = Pipeline::new();
    let mut checked = Pipeline::new();
    let view = View { viewport: LayoutSize::new(200.0, 100.0), density: 1.0, direction: Direction::Ltr };
    for step in 0..4 {
        if step > 0 {
            fire(&mut a, "interaction.pointer.click", 3.0 + f64::from(step));
            fire(&mut b.0, "interaction.pointer.click", 3.0 + f64::from(step));
        }
        phase(&mut reported, &mut a, &view);
        phase(&mut checked, &mut b, &view);
        same(&mut reported, &mut checked, &mut a, &mut b, &view);
        let label = a.id_of(a.runtime().find("screens/app.dsn#app/label").unwrap()).unwrap();
        let held = |pipeline: &Pipeline| {
            let node = pipeline.node_of(label).unwrap();
            pipeline.measurer.as_ref().unwrap().paragraph(node).is_some()
        };
        assert_eq!(held(&reported), step % 2 == 0, "step {step}");
        assert_eq!(held(&reported), held(&checked), "step {step}");
        assert_eq!(quiet(&mut reported, &mut a, &view), 0, "step {step}: a quiet layout reads again");
    }
}

#[test]
fn every_retainer_of_one_scene_hears_its_touched_reads() {
    let source = r#"
thing app
  structure.screen: true
  geometry.size.width: 200
  geometry.size.height: 100
  state.local: { $width = 10 }
  interaction.pointer.click: set $width = $width + 10

  thing sized
    geometry.size.width: $width
    geometry.size.height: 20
"#;
    let mut scene = launched(source);
    let mut first = Pipeline::new();
    let mut second = Pipeline::new();
    let view = View { viewport: LayoutSize::new(200.0, 100.0), density: 1.0, direction: Direction::Ltr };
    for _ in 0..2 {
        phase(&mut first, &mut scene, &view);
        phase(&mut second, &mut scene, &view);
    }
    let sized = scene.id_of(scene.runtime().find("screens/app.dsn#app/sized").unwrap()).unwrap();
    for step in 0..3 {
        fire(&mut scene, "interaction.pointer.click", 3.0 + f64::from(step));
        phase(&mut first, &mut scene, &view);
        phase(&mut second, &mut scene, &view);
        let width = 20.0 + 10.0 * f64::from(step);
        assert_eq!(first.geometry().bounds(sized, Space::Local).unwrap().width, width);
        assert_eq!(second.geometry().bounds(sized, Space::Local).unwrap().width, width, "step {step}");
    }
    assert_eq!(quiet(&mut first, &mut scene, &view), 0, "the first pipeline reads again");
    assert_eq!(quiet(&mut second, &mut scene, &view), 0, "the second pipeline reads again");
}

#[test]
fn a_dropped_retainer_leaves_no_reports_behind() {
    let source = r#"
thing app
  structure.screen: true
  geometry.size.width: 200
  geometry.size.height: 100
  state.local: { $width = 10 }
  interaction.pointer.click: set $width = $width + 10

  thing sized
    geometry.size.width: $width
    geometry.size.height: 20
"#;
    let mut scene = launched(source);
    let view = View { viewport: LayoutSize::new(200.0, 100.0), density: 1.0, direction: Direction::Ltr };
    let mut kept = Pipeline::new();
    phase(&mut kept, &mut scene, &view);
    for step in 0..40 {
        let mut passing = Pipeline::new();
        phase(&mut passing, &mut scene, &view);
        fire(&mut scene, "interaction.pointer.click", 3.0 + f64::from(step));
        phase(&mut passing, &mut scene, &view);
    }
    phase(&mut kept, &mut scene, &view);
    let sized = scene.id_of(scene.runtime().find("screens/app.dsn#app/sized").unwrap()).unwrap();
    assert_eq!(kept.geometry().bounds(sized, Space::Local).unwrap().width, 410.0);
    assert_eq!(quiet(&mut kept, &mut scene, &view), 0, "a quiet layout reads again");
    assert_eq!(scene.report_count(), 1, "only the living retainer keeps reports");
}

#[test]
fn reports_move_with_their_runtime() {
    let source = r#"
thing app
  structure.screen: true
  geometry.size.width: 200
  geometry.size.height: 100
  state.local: { $width = 10 }
  interaction.pointer.click: set $width = $width + 10

  thing sized
    geometry.size.width: $width
    geometry.size.height: 20
"#;
    let mut a = launched(source);
    let mut b = launched(source);
    let view = View { viewport: LayoutSize::new(200.0, 100.0), density: 1.0, direction: Direction::Ltr };
    let mut other = Pipeline::new();
    phase(&mut other, &mut b, &view);
    let mut pipeline = Pipeline::new();
    for _ in 0..2 {
        phase(&mut pipeline, &mut a, &view);
    }
    fire(&mut a, "interaction.pointer.click", 3.0);
    std::mem::swap(a.runtime_mut(), b.runtime_mut());
    phase(&mut pipeline, &mut b, &view);
    let sized = b.id_of(b.runtime().find("screens/app.dsn#app/sized").unwrap()).unwrap();
    assert_eq!(pipeline.geometry().bounds(sized, Space::Local).unwrap().width, 20.0);
    assert_eq!(quiet(&mut pipeline, &mut b, &view), 0, "a quiet layout reads again");
}
