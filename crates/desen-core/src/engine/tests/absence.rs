//! Incomplete designs use the ordinary engine diagnostic channel.
use super::*;

fn design(source: &str) -> (Engine, TickOutput) {
    let package =
        crate::compile::tests::package_of(&[("package.dsn", package::MANIFEST), ("screens/app.dsn", source)]);
    let errors: Vec<_> =
        crate::check::check_package(&package).into_iter().filter(Diagnostic::is_error).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    (engine, out)
}

#[test]
fn missing_sticky_edges_use_the_general_relationship_diagnostic() {
    let (mut engine, out) = design(
        "thing app\n  geometry.size: 80\n  geometry.position: sticky\n  appearance.fill.color: #FF0000\n",
    );
    let warnings: Vec<_> = out.diagnostics.iter().filter(|d| d.code == "R7019").collect();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].message.contains("geometry.position.sticky.edges"));
    let thing = engine.find("screens/app.dsn#app").unwrap();
    let geometry = engine.pipeline.geometry();
    assert_eq!(
        engine.program.leaf(&geometry, thing, crate::leaf!("geometry.position.sticky.edges")),
        Value::None
    );
    assert_eq!(
        engine.program.leaf(&geometry, thing, crate::leaf!("geometry.position.sticky.offset")),
        Value::None
    );
}

#[test]
fn an_incomplete_border_warns_even_without_area_and_does_not_invent_paint() {
    for dimensions in ["", "  geometry.size: 80\n  appearance.fill.color: #FF0000\n"] {
        let source = format!("thing app\n{dimensions}  appearance.border.width: 1\n");
        let (mut engine, out) = design(&source);
        let warnings: Vec<_> = out.diagnostics.iter().filter(|d| d.code == "R7019").collect();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(warnings[0].severity, desen_frame::Severity::Warning);
        assert!(warnings[0].message.contains("appearance.border.color"));
        assert!(warnings[0].message.contains("appearance.border.style"));
        assert!(warnings[0].message.contains("appearance.border.alignment"));
        let thing = engine.find("screens/app.dsn#app").unwrap();
        let geometry = engine.pipeline.geometry();
        assert_eq!(
            engine.program.leaf(&geometry, thing, crate::leaf!("appearance.border.color")),
            Value::None
        );
        if !dimensions.is_empty() {
            let parts = frame_parts(&out);
            assert_eq!(rect_fills(&parts), [rgba(0xFF0000)], "the valid fill still draws");
            assert!(
                parts
                    .iter()
                    .filter_map(|p| match p {
                        PartKind::Rect(r) => Some(r),
                        _ => None,
                    })
                    .all(|r| r.borders.top.width == 0.0)
            );
        }
    }
}

#[test]
fn relationships_follow_resolved_design_sources_and_clear_after_a_state_change() {
    let (mut engine, first) = design(
        r##"thing app
  geometry.size: 80
  appearance.fill.color: #FFFFFF
  appearance.border.width: 2
  appearance.border.color: $paint
  structure.spread: { appearance.border.style: solid, appearance.border.alignment: inside }
  state.local: { $paint: color? }
  interaction.keyboard.key("Enter", press): set $paint = #FF0000
"##,
    );
    assert!(
        first.diagnostics.iter().any(|d| d.code == "R7019" && d.message.contains("appearance.border.color"))
    );
    engine.send(key(3.0, 1, "Enter", false));
    let next = tick(&mut engine, 4.0);
    assert!(next.diagnostics.is_empty(), "{:?}", next.diagnostics);
    assert!(frame_parts(&next).iter().any(|p| matches!(p, PartKind::Rect(r) if r.borders.top.width == 2.0 && r.borders.top.paint == FramePaint::Solid(rgba(0xFF0000)))));
    for properties in [
        "appearance.border.radius: 6",
        "appearance.border.width: 0",
        "appearance.border.width: 1\n  appearance.border.color: #00000000\n  appearance.border.style: solid\n  appearance.border.alignment: inside",
    ] {
        let (_, out) = design(&format!("thing app\n  geometry.size: 80\n  {properties}\n"));
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    }
}

#[test]
fn incomplete_text_and_scroll_warn_without_fabricating_configuration() {
    let (_, text) = design("thing app\n  geometry.size: 80\n  content.text.value: \"Hello\"\n");
    assert!(text.diagnostics.iter().any(|d| d.code == "R7019"
        && d.message.contains("content.text.font")
        && d.message.contains("content.text.fill")));
    assert!(frame_parts(&text).iter().all(|p| !matches!(p, PartKind::Text(_))));
    let (_, scroll) = design("thing app\n  geometry.size: 80\n  scroll.scrollable: true\n");
    assert!(scroll.diagnostics.iter().any(|d| d.code == "R7019"
        && d.message.contains("scroll.axis")
        && d.message.contains("scroll.pan.bounds")));
}

#[test]
fn an_unsupported_font_is_reported_instead_of_substituting_sans() {
    let (_, out) = design(
        r##"thing app
  geometry.size: 80
  content.text.value: "Hello"
  content.text.font: emoji
  content.text.weight: 400
  content.text.size: 14
  content.text.alignment: start
  content.text.vertical-alignment: top
  content.text.wrapping: off
  content.text.overflow: visible
  content.text.fill: #000000
"##,
    );
    assert!(out.diagnostics.iter().any(|d| d.code == "R7403" && d.message.contains("content.text.font")));
    assert!(frame_parts(&out).iter().all(|p| !matches!(p, PartKind::Text(_))));
}

#[test]
fn an_absent_focusable_value_never_opts_an_input_into_focus() {
    let (mut engine, out) = design(
        r##"thing app
  geometry.size: 100
  layout.flow: vertical
  layout.distribution.alignment: start
  layout.distribution.justification: start
  layout.distribution.distribution: packed
  state.local: { $permission: (boolean | auto)? }
  interaction.keyboard.key("F6", press): set $permission = auto
  interaction.keyboard.key("F7", press): set $permission = none

  thing field
    geometry.size: 80
    input.type: line
    input.value: "Text"
    input.editable: true
    input.keyboard-type: default
    input.caret.width: 1
    input.caret.color: #000000
    interaction.focus.focusable: $permission
    accessibility.label: "Field"
    content.text.font: sans
    content.text.weight: 400
    content.text.size: 14
    content.text.alignment: start
    content.text.vertical-alignment: top
    content.text.wrapping: off
    content.text.overflow: visible
    content.text.fill: #000000
"##,
    );
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    engine.send(key(3.0, 1, "Tab", false));
    tick(&mut engine, 4.0);
    assert_eq!(engine.focused(), None, "absence is not auto even on an editable input");
    engine.send(key(5.0, 2, "F6", false));
    tick(&mut engine, 6.0);
    engine.send(key(7.0, 3, "Tab", false));
    tick(&mut engine, 8.0);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/field"));
    engine.send(key(9.0, 4, "F7", false));
    tick(&mut engine, 10.0);
    assert_eq!(engine.focused(), None, "removing the authored permission ends focus");
}

#[test]
fn runtime_structural_spreads_keep_the_existing_exclusion_rule() {
    let (_, out) = design(
        "thing app\n  geometry.size: 80\n  state.local: { $configuration: any = { structure.package.source: \"unchanged\" } }\n  structure.spread: $configuration\n",
    );
    assert!(
        out.diagnostics.iter().any(|d| d.code == "R7015" && d.message.contains("structure.package.source")),
        "{:?}",
        out.diagnostics
    );
}
