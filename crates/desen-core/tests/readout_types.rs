//! Raw design values and observations retain absence until their source exists.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::check::check_files;
use desen_core::eval::package_map::package_value;
use desen_core::syntax::document::Content;
use desen_core::value::{Color, Value};
use std::rc::Rc;

#[test]
fn a_checked_canvas_guard_distinguishes_unobserved_false_and_true() {
    let unguarded = diagnostics("boolean", "self.interaction.pointer.hovered and true");
    assert!(unguarded.iter().any(|d| d.code == "D2303"), "{unguarded:?}");
    let source = "page home\n\nthing home\n  structure.screen: true\n  state.derived: { $observed = self.interaction.pointer.hovered }\n  identity.metadata: { observed: $observed }\n  appearance.fill.color: $observed == true ? #FF0000 : $observed == false ? #00FF00 : #0000FF\n";
    let files = vec![
        (
            "package.dsn".to_string(),
            Content::Text(Rc::from(
                "desen 1\n\npackage acme/observations\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
            )),
        ),
        ("pages/home.dsn".to_string(), Content::Text(Rc::from(source))),
    ];
    let folder = desen_core::syntax::read_folder(files, &[]);
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    let checked = desen_core::check::check_package(&folder.package);
    assert!(checked.is_empty(), "{checked:?}");
    let record = |fields: &[(&str, Value)]| {
        Value::record(fields.iter().map(|(name, value)| (Rc::from(*name), value.clone())).collect())
    };
    for (observation, color) in [
        (Value::None, Color { r: 0, g: 0, b: 255, a: 255 }),
        (Value::Boolean(false), Color { r: 0, g: 255, b: 0, a: 255 }),
        (Value::Boolean(true), Color { r: 255, g: 0, b: 0, a: 255 }),
    ] {
        let forced = if observation.is_none() {
            record(&[])
        } else {
            record(&[("*", record(&[("interaction.pointer.hovered", observation.clone())]))])
        };
        let scope = record(&[
            ("environment", record(&[])),
            ("modes", record(&[])),
            ("arguments", record(&[])),
            ("states", record(&[])),
            ("data", record(&[])),
            ("statuses", record(&[])),
            ("forced", forced),
            ("now", Value::Time(0.0)),
            ("seed", Value::Number(7.0)),
        ]);
        let (Value::List(nodes), _) =
            desen_core::runtime::expand(&package_value(&folder), "pages/home.dsn#home", &scope).unwrap()
        else {
            panic!("canvas roots")
        };
        let Value::Record(root) = &nodes[0] else { panic!("canvas root") };
        let Some(Value::Record(properties)) = root.get("properties") else { panic!("properties") };
        assert_eq!(properties.get("identity.metadata"), Some(&record(&[("observed", observation)])));
        assert_eq!(properties.get("appearance.fill.color"), Some(&Value::Color(color)));
        assert_eq!(root.get("diagnostics"), Some(&Value::list(Vec::new())));
    }
}

#[test]
fn controller_and_source_observations_preserve_canvas_absence_in_their_types() {
    for (ty, expression) in [
        ("boolean", "self.content.text.editing"),
        ("boolean", "self.interaction.pointer.hovered"),
        ("boolean", "self.interaction.pointer.pressed"),
        ("boolean", "self.interaction.pointer.captured"),
        ("boolean", "self.interaction.pointer.approaching"),
        ("desen::Modifiers", "self.interaction.keyboard.modifiers"),
        ("list<text>", "self.interaction.keyboard.held"),
        ("boolean", "self.interaction.focus.focus-visible"),
        ("boolean", "self.interaction.focus.focus-within"),
        ("boolean", "self.manipulation.selected"),
        ("boolean", "self.manipulation.dragging"),
        ("boolean", "self.manipulation.drag-over"),
        ("boolean", "self.scroll.momentum"),
        ("boolean", "self.input.validation.valid"),
        ("boolean", "self.input.validation.touched"),
        ("boolean", "self.state.history.can-undo"),
        ("boolean", "self.state.history.can-redo"),
        ("boolean", "self.accessibility.focus"),
        ("desen::LoadStatus", "self.content.image.status"),
        ("desen::MediaStatus", "self.content.video.status"),
        ("desen::MediaStatus", "self.content.audio.status"),
        ("desen::LoadStatus", "self.content.embedded.status"),
        ("list<{ screen: text, arguments: map<any> }>", "self.navigation.history"),
        ("{ screen: text, arguments: map<any>, overlay: boolean }", "self.navigation.current"),
        ("list<desen::Diagnostic>", "self.structure.package.diagnostics"),
    ] {
        let bad = diagnostics(ty, expression);
        assert!(bad.iter().any(|d| d.code == "D2301"), "{expression}: {bad:?}");
        let good = diagnostics(&format!("({ty})?"), expression);
        assert!(good.is_empty(), "{expression}: {good:?}");
    }
}

#[test]
fn optional_boolean_guidance_does_not_choose_the_absent_branch() {
    for expression in [
        "self.existence.visible ? true : false",
        "self.existence.visible and true",
        "not self.existence.visible",
    ] {
        let found = diagnostics("boolean", expression);
        let diagnostic = found.iter().find(|d| d.code == "D2303").unwrap();
        assert!(diagnostic.message.contains("handle `none` explicitly"), "{diagnostic:?}");
        assert!(!diagnostic.message.contains("?? false"));
        assert!(!diagnostic.message.contains("== true"));
    }
}

fn diagnostics(ty: &str, expression: &str) -> Vec<desen_core::diag::Diagnostic> {
    let manifest =
        "desen 1\n\npackage acme/readouts\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
    let page = format!(
        "page home\n\nthing home\n  structure.screen: true\n  state.derived: {{ $observed: {ty} = {expression} }}\n"
    );
    check_files(&[
        ("package.dsn".into(), manifest.as_bytes().to_vec()),
        ("pages/home.dsn".into(), page.into_bytes()),
    ])
    .1
}

#[test]
fn observations_require_an_optional_result_type() {
    for (ty, expression) in [
        ("boolean", "self.geometry.position.sticky.stuck"),
        ("desen::Size", "self.geometry.size.intrinsic"),
        ("desen::Rect", "self.geometry.space.bounds(local)"),
        ("desen::Rect", "self.geometry.space.content(viewport)"),
        ("desen::Point", "self.geometry.space.convert(point(1, 2), local, viewport)"),
        ("desen::Point", "self.scroll.extent"),
        ("desen::Point", "self.interaction.pointer.delta(local)"),
        ("boolean", "self.content.text.truncated"),
        ("number", "self.responsive.container.width"),
        ("number", "self.input.caret.position"),
        ("desen::PointerType", "self.interaction.pointer.type"),
        ("number", "self.interaction.pointer.pressure"),
    ] {
        let bad = diagnostics(ty, expression);
        assert!(
            bad.iter().any(|diagnostic| diagnostic.code == "D2301"),
            "{expression} must retain measurement absence: {bad:?}"
        );
        let good = diagnostics(&format!("{ty}?"), expression);
        assert!(good.is_empty(), "{expression}: {good:?}");
    }
}

#[test]
fn explicit_measurement_guards_have_non_optional_results() {
    for (ty, expression) in [
        ("boolean", "self.content.text.truncated ?? false"),
        ("number", "self.geometry.space.bounds(local).width ?? 0"),
        ("desen::Point", "self.scroll.extent ?? point(0, 0)"),
    ] {
        let found = diagnostics(ty, expression);
        assert!(found.is_empty(), "{expression}: {found:?}");
    }
}

#[test]
fn property_reads_preserve_assignment_absence() {
    for (ty, expression) in [
        ("boolean", "self.input.editable"),
        ("boolean", "self.existence.visible"),
        ("number", "self.layout.child.shrink"),
        ("length", "self.layout.distribution.padding.top"),
        ("desen::Paint", "self.content.text.fill"),
        ("text", "self.content.text.value"),
    ] {
        let bad = diagnostics(ty, expression);
        assert!(bad.iter().any(|diagnostic| diagnostic.code == "D2301"), "{expression}: {bad:?}");
        let good = diagnostics(&format!("{ty}?"), expression);
        assert!(good.is_empty(), "{expression}: {good:?}");
    }
}
