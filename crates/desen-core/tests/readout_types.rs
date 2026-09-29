//! Raw design values and observations retain absence until their source exists.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::check::check_files;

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
