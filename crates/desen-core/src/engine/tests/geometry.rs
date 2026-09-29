//! Geometry readouts read from a running package's expressions
//! (schema/01 G13, schema/00 §10).

use super::package::{MANIFEST, loaded, shown};
use super::*;

/// A 400 × 300 window: `framed` is 200 × 100 at (10, 10) with uneven
/// paddings and a border; `list` is a scroller below it. `widths` and
/// `heights` have one copy per value their `each` reads, so their sources
/// read the geometry while the things mount, before their first layout.
const APP: &str = "thing app
  geometry.size: fill
  layout.flow: vertical
  layout.distribution.padding: 10
  state.derived: { $local = @framed.geometry.space.content(local), $viewport = @framed.geometry.space.content(viewport), $world = @list.geometry.space.content(world), $bounds = @framed.geometry.space.bounds(local) }

  thing framed
    geometry.size.width: 200
    geometry.size.height: 100
    layout.distribution.padding.top: 6
    layout.distribution.padding.end: 8
    layout.distribution.padding.bottom: 4
    layout.distribution.padding.start: 12
    appearance.border.width: 3
    appearance.border.color: #000000

  thing list
    geometry.size.width: 200
    geometry.size.height: 60
    layout.distribution.padding: 5
    scroll.scrollable: true

  thing widths
    content.text.value: \"{$width}\"
    structure.each: compact([$local.width]) as $width

  thing heights
    content.text.value: \"{$height}\"
    structure.each: compact([$bounds.height]) as $height

  thing local
    content.text.value: \"{$local.x} {$local.y} {$local.width} {$local.height}\"

  thing viewport
    content.text.value: \"{$viewport.x} {$viewport.y} {$viewport.width} {$viewport.height}\"

  thing world
    content.text.value: \"{$world.x} {$world.y} {$world.width} {$world.height}\"
";

/// `geometry.space.content` (schema/01 G13, L1): the content box, the
/// border box inset by the paddings, whatever the border; a scroller's is
/// its own box's. A value read while its things mount, before their first
/// layout, reads them as never laid out (schema/00 §10.7) rather than
/// failing, and the first frame's layout passes settle it (07 §7.2).
#[test]
fn the_content_box_is_read_in_every_space() {
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", APP.as_bytes())]);
    assert_eq!(shown(&mut engine, "local"), Value::text("12 6 180 90"));
    assert_eq!(shown(&mut engine, "viewport"), Value::text("22 16 180 90"));
    assert_eq!(shown(&mut engine, "world"), Value::text("5 5 190 50"));
    let copies: Vec<Value> = ["widths[180]", "heights[100]"]
        .iter()
        .map(|copy| {
            let copy = engine.find(&format!("screens/app.dsn#app/{copy}")).expect("a copy per value");
            let geometry = engine.pipeline.geometry();
            engine.program.leaf(&geometry, copy, crate::leaf!("content.text.value"))
        })
        .collect();
    assert_eq!(copies, [Value::text("180"), Value::text("100")]);
}

#[test]
fn geometry_read_before_the_first_layout_is_unmeasured() {
    let app = "thing app\n  geometry.size: 80\n  state.local: { $bounds: desen::Rect?, $content: desen::Rect?, $point: desen::Point? }\n  lifecycle.mount: [ set $bounds = self.geometry.space.bounds(viewport), set $content = self.geometry.space.content(local), set $point = self.geometry.space.convert({ x: 12, y: 8 }, local, viewport), ]\n";
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", app.as_bytes())]);
    for state in ["bounds", "content", "point"] {
        assert_eq!(engine.state("screens/app.dsn#app", state), Some(Value::None), "{state}");
    }
    let thing = engine.find("screens/app.dsn#app").unwrap();
    assert!(engine.pipeline.geometry().laid_out(thing));
    let invalid_space = app.replace("bounds(viewport)", "bounds(self)");
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", &invalid_space)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.iter().any(|d| d.code == "R7011"), "{:?}", out.diagnostics);
}

#[test]
fn controller_readouts_are_observed_before_mount_handlers_read_them() {
    let app = "thing app\n  geometry.size: 80\n  state.local: { $hovered: boolean?, $pressed: boolean?, $captured: boolean?, $within: boolean?, $visible: boolean?, $editing: boolean? }\n  lifecycle.mount: [ set $hovered = self.interaction.pointer.hovered, set $pressed = self.interaction.pointer.pressed, set $captured = self.interaction.pointer.captured, set $within = self.interaction.focus.focus-within, set $visible = self.interaction.focus.focus-visible, set $editing = self.content.text.editing, ]\n  appearance.border.radius: self.interaction.pointer.hovered == true ? 8 : 0\n";
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", app.as_bytes())]);
    for state in ["hovered", "pressed", "captured", "within", "visible", "editing"] {
        assert_eq!(engine.state("screens/app.dsn#app", state), Some(Value::Boolean(false)), "{state}");
    }
}

#[test]
fn the_first_layout_publishes_measured_zero_and_false_readouts() {
    let fake = Rc::new(RefCell::new(Fake::default()));
    fake.borrow_mut().add(1, None, &[("geometry.size", n(0.0))]);
    fake.borrow_mut().add(2, Some(1), &[("geometry.size", n(0.0))]);
    assert!(fake.borrow().readouts.is_empty());
    let (mut engine, _) = started(&fake, 400.0, 300.0);
    let measured = fake.borrow();
    assert_eq!(measured.readout(1, "scroll.extent"), Some(pipeline::point_value(0.0, 0.0)));
    assert_eq!(measured.readout(1, "content.text.truncated"), Some(Value::Boolean(false)));
    assert_eq!(measured.readout(1, "geometry.position.sticky.stuck"), Some(Value::Boolean(false)));
    assert_eq!(
        measured.readout(1, "appearance.overflow"),
        Some(pipeline::record(&[("x", Value::Boolean(false)), ("y", Value::Boolean(false))]))
    );
    assert_eq!(measured.readout(2, "responsive.container.width"), Some(n(0.0)));
    assert_eq!(measured.readout(2, "responsive.container.height"), Some(n(0.0)));
    let readouts = measured.readouts.clone();
    drop(measured);
    tick(&mut engine, 4.0);
    assert_eq!(fake.borrow().readouts, readouts);
}

#[test]
fn an_unmeasured_hidden_thing_has_no_box_and_keeps_its_last_measurement_after_hiding() {
    let app = "thing app\n  geometry.size: 80\n  state.local: { $visible = false }\n  state.derived: { $box = @child.geometry.space.bounds(viewport) }\n  interaction.keyboard.key(\"Enter\", press): set $visible = not $visible\n\n  thing child\n    geometry.size: 20\n    existence.visible: $visible\n";
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", app.as_bytes())]);
    assert_eq!(engine.state("screens/app.dsn#app", "box"), Some(Value::None));
    engine.send(key(4.0, 1, "Enter", false));
    tick(&mut engine, 5.0);
    let measured = engine.state("screens/app.dsn#app", "box");
    assert!(matches!(measured, Some(Value::Record(_))));
    engine.send(key(6.0, 2, "Enter", false));
    tick(&mut engine, 7.0);
    assert_eq!(engine.state("screens/app.dsn#app", "box"), measured);
}

#[test]
fn controller_observations_follow_input_and_initialize_each_remount() {
    let app = "thing app\n  geometry.size: 80\n  state.local: { $present = true, $atMount: boolean? }\n  interaction.keyboard.key(\"Enter\", press): set $present = not $present\n\n  thing child\n    geometry.size: 20\n    existence.mounted: $present\n    state.derived: { $hovered = self.interaction.pointer.hovered }\n    lifecycle.mount: set $atMount = self.interaction.pointer.hovered\n";
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", app.as_bytes())]);
    assert_eq!(engine.state("screens/app.dsn#app", "atMount"), Some(Value::Boolean(false)));
    engine.send(pointer(4.0, 1, PointerPhase::Move, 10.0, 10.0));
    tick(&mut engine, 5.0);
    assert_eq!(engine.state("screens/app.dsn#app/child", "hovered"), Some(Value::Boolean(true)));
    engine.send(pointer(6.0, 2, PointerPhase::Move, 200.0, 200.0));
    tick(&mut engine, 7.0);
    assert_eq!(engine.state("screens/app.dsn#app/child", "hovered"), Some(Value::Boolean(false)));
    engine.send(key(8.0, 3, "Enter", false));
    tick(&mut engine, 9.0);
    assert!(engine.find("screens/app.dsn#app/child").is_none());
    engine.send(key(10.0, 4, "Enter", false));
    tick(&mut engine, 11.0);
    assert_eq!(engine.state("screens/app.dsn#app", "atMount"), Some(Value::Boolean(false)));
    assert_eq!(engine.state("screens/app.dsn#app/child", "hovered"), Some(Value::Boolean(false)));
}

#[test]
fn an_empty_input_model_reports_its_real_zero_caret() {
    let app = "thing app\n  geometry.size: 80\n\n  thing field\n    geometry.size.width: 80\n    geometry.size.height: 20\n    input.type: line\n    accessibility.label: \"Field\"\n    input.value: \"\"\n    state.derived: { $caret = self.input.caret.position }\n";
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", app.as_bytes())]);
    assert_eq!(engine.state("screens/app.dsn#app/field", "caret"), Some(Value::None));
    click(&mut engine, 4.0, 1, 10.0, 10.0);
    tick(&mut engine, 6.0);
    assert_eq!(engine.state("screens/app.dsn#app/field", "caret"), Some(n(0.0)));
}

#[test]
fn text_measurements_retain_absence_when_their_producer_is_unavailable() {
    let fake = Rc::new(RefCell::new(Fake::default()));
    fake.borrow_mut().add(
        1,
        None,
        &[
            ("geometry.size.width", n(200.0)),
            ("geometry.size.height", n(40.0)),
            ("content.text.value", text("Measured text")),
            ("content.text.font", sym("mono")),
            ("content.text.size", n(14.0)),
        ],
    );
    let mut engine = Engine::with_scene(Shared(fake.clone()));
    engine.pipeline.measurer = None;
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    for path in ["content.text.metrics", "content.text.truncated"] {
        assert_eq!(fake.borrow().readout(1, path).unwrap_or(Value::None), Value::None, "{path}");
    }

    engine.pipeline.measurer =
        Some(crate::text::TextMeasurer::new(crate::text::FontRegistry::bundled().unwrap()));
    engine.dirty = true;
    tick(&mut engine, 3.0);
    let metrics = fake.borrow().readout(1, "content.text.metrics").unwrap();
    let Value::Record(metrics) = metrics else { panic!("a real paragraph must report its metrics") };
    assert!(matches!(metrics.get("width"), Some(Value::Number(width)) if *width > 0.0));
    engine.pipeline.measurer = None;
    fake.borrow_mut().set(1, "geometry.size.width", n(201.0));
    engine.dirty = true;
    tick(&mut engine, 4.0);
    for path in ["content.text.metrics", "content.text.truncated"] {
        assert_eq!(fake.borrow().readout(1, path).unwrap_or(Value::None), Value::None, "{path}");
    }
}
