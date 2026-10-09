//! The document function exposes existing value facets without a
//! completion search, mutations or invented property values.

use super::*;

fn field(value: &Value, name: &str) -> Value {
    let Value::Record(fields) = value else { panic!("record expected") };
    fields.get(name).unwrap().clone()
}

fn document() -> Value {
    let files = record(&[
        ("package.dsn", text("desen 1\n\npackage test/controls\n  version: \"0.0.0\"\n  engine: \"1.0\"\n")),
        ("pages/home.dsn", text("page home\n\nthing box\n\nthing instance\n  structure.instance: chip\n")),
        (
            "templates/chip.dsn",
            text(
                "thing chip\n  structure.template: true\n  structure.parameters: { $size: sm | md, $on: boolean, $ink: color, $value: bind text }\n",
            ),
        ),
        ("variables/space.dsn", text("variables space: length\n  small: 4\n")),
        ("variables/ink.dsn", text("variables ink: color\n  accent: #0D99FF\n")),
    ]);
    let mut env = FakeEnv::new().var("files", files);
    let parsed = run_in(&mut env, "parse-package($files)").unwrap();
    assert_eq!(field(&parsed, "diagnostics"), list(vec![]));
    field(&parsed, "document")
}

fn controls(env: &mut FakeEnv, thing: &str, key: &str) -> Value {
    run_in(env, &format!("value-controls($document, \"pages/home.dsn#{thing}@{key}\")")).unwrap()
}

fn texts(items: &[&str]) -> Value {
    list(items.iter().map(|item| text(item)).collect())
}

#[test]
fn value_controls_reads_boolean_enum_literal_and_typed_token_facets_without_writing() {
    let original = document();
    let mut env = FakeEnv::new().var("document", original.clone());
    let visible = controls(&mut env, "box", "existence.visible");
    assert_eq!(field(&visible, "choices"), texts(&["true", "false"]));
    assert_eq!(field(&visible, "inputs"), texts(&[]));
    let flow = controls(&mut env, "box", "layout.flow");
    assert_eq!(
        field(&flow, "choices"),
        texts(&["horizontal", "vertical", "wrap", "grid", "overlay", "free"])
    );
    let gap = controls(&mut env, "box", "layout.distribution.gap");
    assert_eq!(field(&gap, "choices"), texts(&["var(space.small)", "-var(space.small)"]));
    assert_eq!(field(&gap, "inputs"), texts(&["length"]));
    let fill = controls(&mut env, "box", "appearance.fill.color");
    assert_eq!(field(&fill, "choices"), texts(&["var(ink.accent)"]));
    assert_eq!(field(&fill, "inputs"), texts(&["color"]));
    assert_eq!(field(&controls(&mut env, "box", "geometry.size.width"), "inputs"), texts(&["length"]));
    let grow = controls(&mut env, "box", "layout.child.grow");
    assert_eq!(field(&grow, "choices"), texts(&["0", "1", "2", "3"]));
    assert_eq!(field(&grow, "inputs"), texts(&["number"]));
    assert_eq!(env.vars.get("document"), Some(&original));
}

#[test]
fn value_controls_uses_template_parameter_types_and_keeps_complex_values_in_text() {
    let mut env = FakeEnv::new().var("document", document());
    assert_eq!(field(&controls(&mut env, "instance", "size"), "choices"), texts(&["sm", "md"]));
    assert_eq!(field(&controls(&mut env, "instance", "on"), "choices"), texts(&["true", "false"]));
    let ink = controls(&mut env, "instance", "ink");
    assert_eq!(field(&ink, "choices"), texts(&["var(ink.accent)"]));
    assert_eq!(field(&ink, "inputs"), texts(&["color"]));
    for (thing, key) in [
        ("box", "appearance.border"),
        ("box", "state.local"),
        ("box", "interaction.pointer.click"),
        ("instance", "value"),
    ] {
        let result = controls(&mut env, thing, key);
        assert_eq!(field(&result, "choices"), texts(&[]), "{key}");
        assert_eq!(field(&result, "inputs"), texts(&[]), "{key}");
    }
}

#[test]
fn value_controls_rejects_missing_things_and_declares_the_metadata_result_type() {
    let mut env = FakeEnv::new().var("document", document());
    assert_eq!(
        run_in(&mut env, "value-controls($document, \"pages/home.dsn#missing@existence.visible\")")
            .map_err(|e| e.code),
        Err("R7005")
    );
    assert_eq!(
        run_in(&mut env, "value-controls({}, \"pages/home.dsn#box@existence.visible\")").map_err(|e| e.code),
        Err("R7006")
    );
    let checked = crate::check::check_value(
        "content.text.value",
        "join(value-controls($document, $target).choices, \",\")",
    );
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
}
