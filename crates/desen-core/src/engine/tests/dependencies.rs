//! Normal dependency lowering must preserve lexical package instances.

use super::*;
use crate::base::archive::{Archive, Entry};

fn package(identity: &str, version: &str, entry: bool, uses: &str) -> String {
    let entry = if entry { "  entry: app\n" } else { "" };
    format!("desen 1\n\npackage {identity}\n  version: \"{version}\"\n  engine: \"1.0\"\n{entry}{uses}")
}

fn load_into(engine: &mut Engine, files: &[(&str, &str)], time: f64) {
    let entries = files
        .iter()
        .map(|(path, text)| Entry { path: path.to_string(), bytes: text.as_bytes().to_vec() })
        .collect();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let Reply::Load(result) = engine
        .send(Message { t: time, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load result")
    };
    assert!(result.ok, "{:#?}", result.diagnostics);
    engine.send(launch(time + 1.0, 400.0, 300.0));
    let out = tick(engine, time + 2.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
}

#[test]
fn transitive_aliases_versions_and_variables_are_distinct() {
    let app = package(
        "test/app",
        "0.0.0",
        true,
        "  uses\n    icons: \"acme/icons@0.2.0\"\n    ui: \"acme/ui@0.1.0\"\n",
    );
    let ui = package("acme/ui", "0.1.0", false, "  uses\n    icons: \"acme/icons@0.1.0\"\n");
    let old = package("acme/icons", "0.1.0", false, "");
    let new = package("acme/icons", "0.2.0", false, "");
    let counter = "thing counter\n  structure.template: true\n  state.local: { $count: number = 0 }\n  state.derived: { $label = var(labels.value) }\n  content.text.value: $label\n  lifecycle.mount: set $count = $count + 1\n";
    let mut engine = Engine::new();
    load_into(
        &mut engine,
        &[
            ("package.dsn", &app),
            (
                "pages/app.dsn",
                "page app\n\nthing app\n  layout.flow: vertical\n  structure.screen: true\n\n  thing direct\n    structure.instance: icons::counter\n\n  thing wrapper\n    structure.instance: ui::panel\n",
            ),
            ("packages/icons/package.dsn", &new),
            ("packages/icons/templates/counter.dsn", counter),
            ("packages/icons/variables/labels.dsn", "variables labels: text\n  value: \"direct\"\n"),
            ("packages/ui/package.dsn", &ui),
            (
                "packages/ui/templates/panel.dsn",
                "thing panel\n  structure.template: true\n\n  thing inner\n    structure.instance: icons::counter\n",
            ),
            ("packages/ui/packages/icons/package.dsn", &old),
            ("packages/ui/packages/icons/templates/counter.dsn", counter),
            (
                "packages/ui/packages/icons/variables/labels.dsn",
                "variables labels: text\n  value: \"nested\"\n",
            ),
        ],
        1.0,
    );
    assert_eq!(engine.state("screens/app.dsn#app/direct", "label"), Some(Value::text("direct")));
    assert_eq!(engine.state("screens/app.dsn#app/wrapper/.inner", "label"), Some(Value::text("nested")));
    assert_eq!(engine.state("screens/app.dsn#app/direct", "count"), Some(Value::Number(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app/wrapper/.inner", "count"), Some(Value::Number(1.0)));
}

#[test]
fn instance_overrides_preserve_both_lifecycle_layers() {
    let app = package("test/app", "0.0.0", true, "  uses\n    ui: \"acme/ui@0.1.0\"\n");
    let ui = package("acme/ui", "0.1.0", false, "");
    let mut engine = Engine::new();
    load_into(
        &mut engine,
        &[
            ("package.dsn", &app),
            (
                "pages/app.dsn",
                "page app\n\nthing app\n  state.local: { $mounted: number = 0 }\n  structure.screen: true\n\n  thing item\n    content.text.value: \"authored override\"\n    lifecycle.mount: set $mounted = $mounted + 1\n    structure.instance: ui::counter\n",
            ),
            ("packages/ui/package.dsn", &ui),
            (
                "packages/ui/templates/counter.dsn",
                "thing counter\n  structure.template: true\n  state.local: { $count: number = 0 }\n  state.derived: { $rendered = self.content.text.value }\n  content.text.value: \"template\"\n  lifecycle.mount: set $count = $count + 1\n",
            ),
        ],
        1.0,
    );
    assert_eq!(engine.state("screens/app.dsn#app", "mounted"), Some(Value::Number(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app/item", "count"), Some(Value::Number(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app/item", "rendered"), Some(Value::text("authored override")));
}

#[test]
fn loading_another_library_version_starts_a_new_runtime() {
    for (version, initial, time) in [("0.1.0", 4, 1.0), ("0.2.0", 8, 10.0)] {
        // A successful load is final; each opening owns a new engine (09 §4.2).
        let mut engine = Engine::new();
        let app = package("test/app", "0.0.0", true, &format!("  uses\n    ui: \"acme/ui@{version}\"\n"));
        let ui = package("acme/ui", version, false, "");
        let counter = format!(
            "thing counter\n  structure.template: true\n  state.local: {{ $count: number = {initial} }}\n  content.text.value: \"{{$count}}\"\n  lifecycle.mount: set $count = $count + 1\n"
        );
        load_into(
            &mut engine,
            &[
                ("package.dsn", &app),
                (
                    "pages/app.dsn",
                    "page app\n\nthing app\n  structure.screen: true\n\n  thing item\n    structure.instance: ui::counter\n",
                ),
                ("packages/ui/package.dsn", &ui),
                ("packages/ui/templates/counter.dsn", &counter),
            ],
            time,
        );
        assert_eq!(
            engine.state("screens/app.dsn#app/item", "count"),
            Some(Value::Number(f64::from(initial + 1)))
        );
    }
}
