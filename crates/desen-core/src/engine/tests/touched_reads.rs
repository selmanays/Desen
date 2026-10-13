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

/// A paint reads the leaves of the things the scene reports, and reuses
/// the others' values: frames, hits and painted facts stay those of a
/// paint that reads every leaf.
#[test]
fn paints_read_only_touched_leaves() {
    let source = format!(
        r#"
thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 600
  layout.flow: vertical
  state.local: {{ $items: list<number> = {ROWS}, $tint = #336699, $label = "one" }}
  interaction.pointer.click: set $tint = $tint == #336699 ? #993366 : #336699
  interaction.pointer.context: set $label = $label == "one" ? "two" : "one"

  thing tinted
    geometry.size.width: 40
    geometry.size.height: 12
    appearance.fill.color: $tint
    appearance.border.radius: 3

  thing label
    content.text.value: $label
    content.text.fill: #222222

  thing row
    structure.each: $items as $item
    geometry.size.width: 10 + $item
    geometry.size.height: 4
    appearance.fill.color: #446688
    interaction.cursor: pointer
"#
    );
    let mut a = launched(&source);
    let mut b = Unreported(launched(&source));
    let mut reported = Pipeline::new();
    let mut checked = Pipeline::new();
    let view = View { viewport: LayoutSize::new(400.0, 600.0), density: 1.0, direction: Direction::Ltr };
    phase(&mut reported, &mut a, &view);
    phase(&mut checked, &mut b, &view);
    same(&mut reported, &mut checked, &mut a, &mut b, &view);
    let mut reads = Vec::new();
    for (step, event) in
        ["interaction.pointer.click", "", "interaction.pointer.context", "interaction.pointer.click"]
            .into_iter()
            .enumerate()
    {
        let t = 3.0 + step as f64;
        if !event.is_empty() {
            fire(&mut a, event, t);
            fire(&mut b.0, event, t);
        }
        phase(&mut reported, &mut a, &view);
        phase(&mut checked, &mut b, &view);
        crate::engine::draw::take_paint_reads();
        let frame = reported.draw(&mut a, &view, 9.0, None);
        reads.push(crate::engine::draw::take_paint_reads());
        assert_eq!(frame, checked.draw(&mut b, &view, 9.0, None), "step {step}");
        assert_eq!(reported.hits, checked.hits);
        assert_eq!(reported.painted, checked.painted);
    }
    // A quiet paint reads nothing; a change reads one thing's leaves, not
    // the twenty rows'.
    assert_eq!(reads[1], 0, "{reads:?}");
    assert!(reads.iter().all(|&n| n <= 40), "{reads:?}");
}

/// The same runtime with no freshness proof at all: every layout and paint
/// reads every leaf.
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

/// A paint after another runtime takes none of the last runtime's values
/// for a thing it did not paint in between, even with the same thing ids.
#[test]
fn paints_after_a_runtime_change_take_no_old_values() {
    let scene = |shown: &str, fill: &str| {
        format!(
            r#"
thing app
  structure.screen: true
  geometry.size.width: 200
  geometry.size.height: 100
  state.local: {{ $shown = {shown} }}
  interaction.pointer.click: set $shown = not $shown

  thing parent
    existence.visible: $shown
    geometry.size.width: 100
    geometry.size.height: 50

    thing child
      geometry.size.width: 40
      geometry.size.height: 20
      appearance.fill.color: {fill}
"#
        )
    };
    let (a_source, b_source) = (scene("true", "#FF0000"), scene("false", "#0000FF"));
    let (mut a, mut b) = (launched(&a_source), launched(&b_source));
    let (mut fresh_a, mut fresh_b) = (Fresh(launched(&a_source)), Fresh(launched(&b_source)));
    let view = View { viewport: LayoutSize::new(200.0, 100.0), density: 1.0, direction: Direction::Ltr };
    let mut pipeline = Pipeline::new();
    let mut fresh = Pipeline::new();
    // The same history in both: two frames of A, then B.
    for _ in 0..2 {
        phase(&mut pipeline, &mut a, &view);
        phase(&mut fresh, &mut fresh_a, &view);
        let painted = pipeline.draw(&mut a, &view, 2.0, None);
        assert_eq!(painted, fresh.draw(&mut fresh_a, &view, 2.0, None));
    }
    for step in 0..3 {
        if step > 0 {
            fire(&mut b, "interaction.pointer.click", 3.0 + f64::from(step));
            fire(&mut fresh_b.0, "interaction.pointer.click", 3.0 + f64::from(step));
        }
        pipeline.invalidate();
        fresh.invalidate();
        phase(&mut pipeline, &mut b, &view);
        phase(&mut fresh, &mut fresh_b, &view);
        let painted = pipeline.draw(&mut b, &view, 9.0, None);
        assert_eq!(painted, fresh.draw(&mut fresh_b, &view, 9.0, None), "step {step}");
        assert_eq!(pipeline.painted, fresh.painted, "step {step}");
    }
    // B's own values are kept: a quiet paint reads none again.
    crate::engine::draw::take_paint_reads();
    pipeline.draw(&mut b, &view, 9.0, None);
    assert_eq!(crate::engine::draw::take_paint_reads(), 0, "a quiet paint read again");
}

/// Layout and semantics after another runtime at the same version read
/// that runtime: equal version counters of two runtimes say nothing.
#[test]
fn another_runtime_at_the_same_version_is_read_afresh() {
    let scene = |width: u32, text: &str| {
        format!(
            r#"
thing app
  structure.screen: true
  geometry.size.width: 200
  geometry.size.height: 100

  thing child
    geometry.size.width: {width}
    geometry.size.height: 20
    accessibility.role: button
    accessibility.label: "{text}"
"#
        )
    };
    let mut a = launched(&scene(10, "red"));
    let mut b = launched(&scene(20, "blue"));
    let view = View { viewport: LayoutSize::new(200.0, 100.0), density: 1.0, direction: Direction::Ltr };
    let mut pipeline = Pipeline::new();
    let mut semantics = crate::engine::semantics::Semantics::new();
    let mut names = std::collections::BTreeMap::new();
    fn apply(
        names: &mut std::collections::BTreeMap<String, String>,
        diff: Option<desen_frame::SemanticsDiff>,
    ) {
        let Some(diff) = diff else { return };
        for node in diff.add.into_iter().chain(diff.update) {
            names.insert(node.id.clone(), node.name.clone());
        }
        for id in diff.remove {
            names.remove(&id);
        }
    }
    // Both runtimes warm up alike, so their version counters agree.
    let (mut other, mut other_semantics) = (Pipeline::new(), crate::engine::semantics::Semantics::new());
    for _ in 0..2 {
        phase(&mut pipeline, &mut a, &view);
        apply(&mut names, semantics.update(&mut a, &pipeline, 1.0, None, true));
        phase(&mut other, &mut b, &view);
        other_semantics.update(&mut b, &other, 1.0, None, true);
    }
    assert_eq!(a.version(), b.version(), "the runtimes are at the same version");
    phase(&mut pipeline, &mut b, &view);
    apply(&mut names, semantics.update(&mut b, &pipeline, 1.0, None, true));
    let child = b.id_of(b.runtime().find("screens/app.dsn#app/child").unwrap()).unwrap();
    assert_eq!(pipeline.geometry().bounds(child, Space::Local).unwrap().width, 20.0);
    let id = b.identity(child).unwrap().to_string();
    assert_eq!(names.get(&id).map(String::as_str), Some("blue"));
    // A scene that gives versions but no tracker is not the runtime read
    // before either.
    let mut a = launched(&scene(10, "red"));
    let mut unnamed = Unreported(launched(&scene(20, "blue")));
    let (mut pipeline, mut other) = (Pipeline::new(), Pipeline::new());
    for _ in 0..2 {
        phase(&mut pipeline, &mut a, &view);
        phase(&mut other, &mut unnamed, &view);
    }
    assert_eq!(a.version(), unnamed.version(), "the scenes are at the same version");
    phase(&mut pipeline, &mut unnamed, &view);
    assert_eq!(pipeline.geometry().bounds(child, Space::Local).unwrap().width, 20.0);
}

/// Semantics take the viewport bounds the layout computed: a walk over
/// laid-out nodes computes none again, and gives the same bounds.
#[test]
fn semantics_take_the_laid_out_bounds() {
    let source = format!(
        r#"
thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 600
  layout.flow: vertical
  state.local: {{ $items: list<number> = {ROWS}, $label = "one" }}
  interaction.pointer.click: set $label = $label == "one" ? "two" : "one"

  thing row
    structure.each: $items as $item
    geometry.size.width: 10 + $item
    geometry.size.height: 12
    accessibility.role: button
    accessibility.label: "row {{$item}} {{$label}}"
"#
    );
    let mut scene = launched(&source);
    let view = View { viewport: LayoutSize::new(400.0, 600.0), density: 2.0, direction: Direction::Ltr };
    let mut pipeline = Pipeline::new();
    let mut semantics = crate::engine::semantics::Semantics::new();
    phase(&mut pipeline, &mut scene, &view);
    semantics.update(&mut scene, &pipeline, view.density, None, true);
    fire(&mut scene, "interaction.pointer.click", 3.0);
    phase(&mut pipeline, &mut scene, &view);
    crate::engine::scene::take_bounds_calls();
    let diff = semantics.update(&mut scene, &pipeline, view.density, None, true).unwrap();
    assert_eq!(crate::engine::scene::take_bounds_calls(), 0, "laid-out bounds computed again");
    assert_eq!(diff.update.len(), 20);
    style_read_after_the_last_pass();
    for node in &diff.update {
        let thing = scene.id_of(scene.runtime().find(&node.id).unwrap()).unwrap();
        let laid = pipeline.geometry().bounds(thing, Space::Viewport).unwrap();
        let expected = (laid.x * 2.0, laid.y * 2.0, laid.width * 2.0, laid.height * 2.0);
        let given = node.bounds;
        assert_eq!(
            (f64::from(given.x), f64::from(given.y), f64::from(given.width), f64::from(given.height)),
            expected
        );
    }
}

/// A walk makes again only the nodes whose reads, facts, place or bounds
/// changed: the others are the nodes sent.
#[test]
fn semantics_make_only_changed_nodes() {
    let source = format!(
        r#"
thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 600
  layout.flow: vertical
  state.local: {{ $items: list<number> = {ROWS}, $picked = 1 }}
  interaction.pointer.click: set $picked = $picked + 1

  thing picked
    geometry.size.width: 80
    geometry.size.height: 12
    accessibility.role: heading
    accessibility.label: "picked {{$picked}}"

  thing row
    structure.each: $items as $item
    geometry.size.width: 10 + $item
    geometry.size.height: 12
    accessibility.role: heading
    accessibility.label: "row {{$item}}"
"#
    );
    let mut scene = launched(&source);
    let view = View { viewport: LayoutSize::new(400.0, 600.0), density: 1.0, direction: Direction::Ltr };
    let mut pipeline = Pipeline::new();
    let mut semantics = crate::engine::semantics::Semantics::new();
    let mut names = std::collections::BTreeMap::new();
    let mut builds = Vec::new();
    for step in 0..4 {
        if step > 0 {
            fire(&mut scene, "interaction.pointer.click", 3.0 + f64::from(step));
        }
        phase(&mut pipeline, &mut scene, &view);
        crate::engine::semantics::take_node_builds();
        if let Some(diff) = semantics.update(&mut scene, &pipeline, view.density, None, true) {
            for node in diff.add.into_iter().chain(diff.update) {
                names.insert(node.id.clone(), node.name.clone());
            }
        }
        builds.push(crate::engine::semantics::take_node_builds());
        let picked = scene.id_of(scene.runtime().find("screens/app.dsn#app/picked").unwrap()).unwrap();
        let id = scene.identity(picked).unwrap().to_string();
        assert_eq!(names.get(&id).map(String::as_str), Some(format!("picked {}", step + 1).as_str()));
        assert_eq!(names.len(), 21, "`picked` and the twenty rows");
    }
    // After the first walk, each click makes `picked` again, not the rows.
    assert!(builds[1..].iter().all(|&n| n <= 2), "{builds:?}");
}

/// A layout that stops at its pass budget after its last read changed a
/// style still gives semantics the bounds that style lays out with.
fn style_read_after_the_last_pass() {
    let source = r#"
thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $running = false }
  interaction.pointer.click: set $running = true

  thing parent
    geometry.position: absolute
    geometry.position.x: 100
    geometry.transform.scale: 2
    geometry.size.width: 200
    geometry.size.height: 100

    thing child
      geometry.size.width: $running ? self.geometry.space.bounds(local).width + 1 : 10
      geometry.size.height: 10
      geometry.position: self.geometry.space.bounds(local).width >= 13 ? fixed : relative
      accessibility.role: button
      accessibility.label: "Grow"
"#;
    let mut scene = launched(source);
    let view = View { viewport: LayoutSize::new(400.0, 300.0), density: 1.0, direction: Direction::Ltr };
    let mut pipeline = Pipeline::new();
    let mut semantics = crate::engine::semantics::Semantics::new();
    let layout = |pipeline: &mut Pipeline, scene: &mut running::Running| {
        pipeline.layout_phase(scene, &view, None, &mut |_, _| {});
    };
    layout(&mut pipeline, &mut scene);
    semantics.update(&mut scene, &pipeline, view.density, None, true);
    fire(&mut scene, "interaction.pointer.click", 3.0);
    let mut bounds = std::collections::BTreeMap::new();
    for _ in 0..3 {
        layout(&mut pipeline, &mut scene);
        if let Some(diff) = semantics.update(&mut scene, &pipeline, view.density, None, true) {
            for node in diff.add.into_iter().chain(diff.update) {
                bounds.insert(node.id.clone(), node.bounds);
            }
        }
        let child = scene.id_of(scene.runtime().find("screens/app.dsn#app/parent/child").unwrap()).unwrap();
        let id = scene.identity(child).unwrap().to_string();
        let laid = pipeline.geometry().bounds(child, Space::Viewport).unwrap();
        let given = bounds[&id];
        assert_eq!(
            (f64::from(given.x), f64::from(given.y), f64::from(given.width), f64::from(given.height)),
            (laid.x, laid.y, laid.width, laid.height)
        );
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
