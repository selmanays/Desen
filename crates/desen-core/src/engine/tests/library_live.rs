//! Existing Engine::send regressions for actual isolated source evaluation.

use super::*;
use crate::base::archive::{Archive, Entry};

fn manifest(identity: &str, entry: Option<&str>, uses: &str) -> String {
    let entry = entry.map(|entry| format!("  entry: {entry}\n")).unwrap_or_default();
    format!("desen 1\n\npackage {identity}\n  version: \"0.1.0\"\n  engine: \"1.0\"\n{entry}{uses}")
}

fn loaded(files: &[(&str, &str)]) -> Engine {
    let entries = files
        .iter()
        .map(|(path, text)| Entry { path: path.to_string(), bytes: text.as_bytes().to_vec() })
        .collect();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load result")
    };
    assert!(result.ok, "{:#?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    engine
}

fn root_identity(engine: &Engine) -> String {
    engine
        .pipeline()
        .things()
        .find_map(|thing| engine.identity(thing).filter(|identity| identity.ends_with("#app")))
        .expect("actual mounted app identity")
        .to_string()
}

fn errors(engine: &mut Engine, state: &str) -> Vec<Value> {
    let identity = root_identity(engine);
    match engine.state(&identity, state).expect("host diagnostic readout state") {
        Value::List(errors) => errors.iter().cloned().collect(),
        value => panic!("diagnostics must be a list: {value:?}"),
    }
}

const ONE: &str = "page app\n\nthing app\n  structure.screen: true\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n";
const INNER: &str = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $zero: number = 0, $result: number = 0 }\n  content.text.value: \"{$result}\"\n  lifecycle.mount: set $result = 1 / $zero\n";

#[test]
fn live_source_diagnostics_arrive_next_frame_with_native_metadata() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", ONE),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", INNER),
    ]);
    let first = tick(&mut engine, 3.0);
    assert!(first.diagnostics.is_empty(), "a child's diagnostics must not use the host channel");
    assert!(
        errors(&mut engine, "errors").is_empty(),
        "child notifications cannot run in the frame producing them"
    );
    let second = tick(&mut engine, 4.0);
    assert!(second.diagnostics.is_empty(), "{:#?}", second.diagnostics);
    let found = errors(&mut engine, "errors");
    assert_eq!(found.len(), 1, "actual child evaluation must report its division failure");
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic record") };
    assert_eq!(found.get("code"), Some(&Value::text("R7004")));
    assert_eq!(found.get("file"), Some(&Value::text("pages/inner.dsn")));
    let identity = root_identity(&engine);
    let Some(Value::Text(child)) = found.get("identity") else { panic!("runtime identity") };
    assert!(child.starts_with(&format!("{identity}/preview/+")), "{child}");
    assert!(matches!(found.get("task"), Some(Value::Number(task)) if *task >= 1.0));
    assert_eq!(found.get("time"), Some(&Value::Time(3.0)));
}

#[test]
fn two_live_template_entries_use_distinct_parameter_worlds() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", None, "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  layout.flow: horizontal\n  state.derived: { $first: list<desen::Diagnostic> = @first.structure.package.diagnostics, $second: list<desen::Diagnostic> = @second.structure.package.diagnostics }\n\n  thing first\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"card\"\n\n  thing second\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"card\"\n    structure.package.parameters: { zero: 2 }\n";
    let template = "thing card\n  structure.template: true\n  structure.parameters: { $zero: number = 0 }\n  content.text.value: \"{1 / $zero}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/templates/card.dsn", template),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    assert_eq!(errors(&mut engine, "first").len(), 1, "first source runs the template's default");
    assert!(errors(&mut engine, "second").is_empty(), "second source owns its explicit parameter value");
}

#[test]
fn live_source_viewport_uses_the_real_host_content_box() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = ONE
        .replace("    geometry.size.width:", "    layout.distribution.padding: 10\n    geometry.size.width:");
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  content.text.value: \"{1 / (self.responsive.viewport.width - 60)}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", &host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(
        found.len(),
        1,
        "80px border box minus actual 10px padding on both sides is a 60px source viewport"
    );
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(found.get("code"), Some(&Value::text("R7004")));
}

#[test]
fn a_library_owned_live_source_resolves_its_own_embedded_bytes() {
    let app = manifest("test/app", Some("app"), "  uses\n    ui: \"acme/ui@0.1.0\"\n");
    let library = manifest("acme/ui", None, "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n\n  thing panel\n    structure.instance: ui::panel\n";
    let preview = "thing panel\n  structure.template: true\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("packages/ui/package.dsn", &library),
        ("packages/ui/templates/panel.dsn", preview),
        ("packages/ui/embedded/acme/widget@0.1.0/package.dsn", &source),
        ("packages/ui/embedded/acme/widget@0.1.0/pages/inner.dsn", INNER),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    let identity = format!("{}/panel", root_identity(&engine));
    let Some(Value::List(found)) = engine.state(&identity, "errors") else {
        panic!("the library root diagnostic state")
    };
    assert_eq!(found.len(), 1);
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(
        found.get("code"),
        Some(&Value::text("R7004")),
        "the source comes from ui's folder rather than a missing host pin"
    );
}

#[test]
fn changing_live_parameters_keeps_the_same_native_local_state() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", None, "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $given: number = 1 }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  interaction.keyboard.key(\"g\"): set $given = 2\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"card\"\n    structure.package.parameters: { value: $given }\n";
    let template = "thing card\n  structure.template: true\n  structure.parameters: { $value: number = 0 }\n  state.local: { $saved: number = $value, $zero: number = 0, $result: number = 0 }\n  logic.when($value == 2 and $saved == 1): set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/templates/card.dsn", template),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    assert!(errors(&mut engine, "errors").is_empty());
    engine.send(key(5.0, 1, "g", false));
    tick(&mut engine, 5.0);
    assert!(errors(&mut engine, "errors").is_empty(), "new child diagnostics still wait for next host frame");
    tick(&mut engine, 6.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(
        found.len(),
        1,
        "new parameter 2 must be observed beside the existing local state initialized from 1"
    );
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(found.get("code"), Some(&Value::text("R7004")));
}

#[test]
fn changing_live_modes_invalidates_native_reads_without_remounting() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $mode: light | dark = light }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  interaction.keyboard.key(\"g\"): set $mode = dark\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.modes: { theme: $mode }\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $saved: number = var(numbers.divisor), $zero: number = 0, $result: number = 0 }\n  logic.when(var(numbers.divisor) == 0 and $saved == 1): set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let variables =
        "variables numbers: number\n  mode theme: light | dark\n  divisor\n    light: 1\n    dark: 0\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
        ("embedded/acme/widget@0.1.0/variables/numbers.dsn", variables),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    assert!(errors(&mut engine, "errors").is_empty());
    engine.send(key(5.0, 1, "g", false));
    tick(&mut engine, 5.0);
    tick(&mut engine, 6.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(
        found.len(),
        1,
        "dark token reads must update while the old light-initialized state remains 1"
    );
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(found.get("code"), Some(&Value::text("R7004")));
}

fn document_expression(manifest: &str, path: &str, body: &str) -> String {
    let quoted = |text: &str| {
        crate::syntax::format_value("source", &Value::text(text), true).expect("native text formatter")
    };
    format!(
        "parse-package({{ \"package.dsn\": {}, {}: {} }}).document",
        quoted(manifest),
        quoted(path),
        quoted(body)
    )
}

#[test]
fn a_live_document_keeps_check_errors_and_runs_valid_native_handlers() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: \"wide\"\n  state.local: { $zero: number = 0, $result: number = 0 }\n  lifecycle.mount: set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let expression = document_expression(&source, "pages/inner.dsn", child);
    let host = format!(
        "page app\n\nthing app\n  structure.screen: true\n  state.derived: {{ $document = {expression}, $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }}\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: $document\n"
    );
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    let first = tick(&mut engine, 3.0);
    assert!(
        first.diagnostics.is_empty(),
        "child check/runtime diagnostics do not use the host channel: {:#?}",
        first.diagnostics
    );
    tick(&mut engine, 4.0);
    let found = errors(&mut engine, "errors");
    assert!(found.iter().any(|value| matches!(value, Value::Record(record) if record.get("code").is_some_and(|code| matches!(code, Value::Text(code) if code.starts_with('D'))))), "the actual root check error must stay visible: {found:?}");
    assert!(found.iter().any(|value| matches!(value, Value::Record(record) if record.get("code") == Some(&Value::text("R7004")))), "a valid lifecycle handler must still execute in a real native Engine: {found:?}");
}

#[test]
fn a_live_library_document_uses_its_real_explicit_template_entry() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", None, "");
    let template = "thing card\n  structure.template: true\n  structure.parameters: { $zero: number = 0 }\n  state.local: { $result: number = 0 }\n  lifecycle.mount: set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let expression = document_expression(&source, "templates/card.dsn", template);
    let host = format!(
        "page app\n\nthing app\n  structure.screen: true\n  state.derived: {{ $document = {expression}, $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }}\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: $document\n    structure.package.entry: \"card\"\n"
    );
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(found.len(), 1, "the source library has no fabricated manifest entry");
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(found.get("code"), Some(&Value::text("R7004")));
    assert_eq!(found.get("file"), Some(&Value::text("templates/card.dsn")));
}

#[test]
fn a_failed_source_entry_reports_and_recovers_on_valid_parameters() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", None, "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $given: any = \"wrong\" }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  interaction.keyboard.key(\"g\"): set $given = 1\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"card\"\n    structure.package.parameters: { value: $given }\n";
    let template = "thing card\n  structure.template: true\n  structure.parameters: { $value: number }\n  state.local: { $zero: number = 0, $result: number = 0 }\n  lifecycle.mount: set $result = $value / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/templates/card.dsn", template),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    let failed = errors(&mut engine, "errors");
    assert_eq!(failed.len(), 1, "the bad first argument must produce an actual source launch diagnostic");
    let Value::Record(failed) = &failed[0] else { panic!("native Diagnostic") };
    assert_eq!(failed.get("code"), Some(&Value::text("R7006")));
    assert_eq!(failed.get("file"), Some(&Value::text("templates/card.dsn")));
    assert_eq!(failed.get("time"), Some(&Value::Time(3.0)));
    engine.send(key(5.0, 1, "g", false));
    tick(&mut engine, 5.0);
    tick(&mut engine, 6.0);
    let recovered = errors(&mut engine, "errors");
    assert_eq!(recovered.len(), 1, "valid later parameters must retry the still-unmounted entry");
    let Value::Record(recovered) = &recovered[0] else { panic!("native Diagnostic") };
    assert_eq!(
        recovered.get("code"),
        Some(&Value::text("R7004")),
        "the recovered entry's real mount handler must execute"
    );
    assert_eq!(recovered.get("time"), Some(&Value::Time(5.0)));
}

#[test]
fn rejected_host_thing_parameters_can_recover_before_first_spawn() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", None, "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $ready: boolean = false }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  interaction.keyboard.key(\"g\"): set $ready = true\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"card\"\n    structure.package.parameters: { value: $ready ? 1 : self }\n";
    let template = "thing card\n  structure.template: true\n  structure.parameters: { $value: number }\n  state.local: { $zero: number = 0, $result: number = 0 }\n  lifecycle.mount: set $result = $value / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/templates/card.dsn", template),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    let rejected = errors(&mut engine, "errors");
    assert_eq!(rejected.len(), 1);
    let Value::Record(rejected) = &rejected[0] else { panic!("native Diagnostic") };
    assert_eq!(
        rejected.get("code"),
        Some(&Value::text("R7006")),
        "a real host Thing cannot enter a child before spawn"
    );
    engine.send(key(5.0, 1, "g", false));
    tick(&mut engine, 5.0);
    tick(&mut engine, 6.0);
    let recovered = errors(&mut engine, "errors");
    assert_eq!(recovered.len(), 1);
    let Value::Record(recovered) = &recovered[0] else { panic!("native Diagnostic") };
    assert_eq!(
        recovered.get("code"),
        Some(&Value::text("R7004")),
        "the same owner must create its first native world once parameters become valid"
    );
    assert_eq!(
        recovered.get("time"),
        Some(&Value::Time(5.0)),
        "the actual mount task runs at recovery, not at rejected preflight"
    );
}

#[test]
fn rejected_replacement_options_do_not_reset_an_existing_source_world() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", None, "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $stage: number = 0 }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  interaction.keyboard.key(\"g\"): increment $stage\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"card\"\n    structure.package.parameters: { value: match $stage { 0: 1, 1: self, _: 2 } }\n";
    let template = "thing card\n  structure.template: true\n  structure.parameters: { $value: number }\n  state.local: { $saved: number = $value, $zero: number = 0, $result: number = 0 }\n  logic.when($value == 2 and $saved == 1): set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/templates/card.dsn", template),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    assert!(errors(&mut engine, "errors").is_empty());
    engine.send(key(5.0, 1, "g", false));
    tick(&mut engine, 5.0);
    tick(&mut engine, 6.0);
    let rejected = errors(&mut engine, "errors");
    assert!(rejected.iter().any(
        |value| matches!(value, Value::Record(record) if record.get("code") == Some(&Value::text("R7006")))
    ));
    engine.send(key(7.0, 2, "g", false));
    tick(&mut engine, 7.0);
    tick(&mut engine, 8.0);
    let preserved = errors(&mut engine, "errors");
    assert_eq!(preserved.len(), 1);
    let Value::Record(preserved) = &preserved[0] else { panic!("native Diagnostic") };
    assert_eq!(
        preserved.get("code"),
        Some(&Value::text("R7004")),
        "the new value 2 must coexist with the old state initialized from 1, even after rejected options"
    );
    assert_eq!(preserved.get("time"), Some(&Value::Time(7.0)));
}

#[test]
fn rejected_host_source_parameters_can_recover_before_first_spawn() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", None, "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $ready: boolean = false }\n  data.binding: { $feed = items() }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  interaction.keyboard.key(\"g\"): set $ready = true\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.entry: \"card\"\n    structure.package.parameters: { value: $ready ? { status: ready } : $feed }\n";
    let template = "thing card\n  structure.template: true\n  structure.parameters: { $value: any }\n  state.local: { $zero: number = 0, $result: number = 0 }\n  lifecycle.mount: if $value.status == ready then set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("contract.dsn", "data items(): list<number>\n"),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/templates/card.dsn", template),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    let rejected = errors(&mut engine, "errors");
    assert_eq!(rejected.len(), 1);
    let Value::Record(rejected) = &rejected[0] else { panic!("native Diagnostic") };
    assert_eq!(
        rejected.get("code"),
        Some(&Value::text("R7006")),
        "a real host source capability nested in parameters must be rejected before creating a child world"
    );
    engine.send(key(5.0, 1, "g", false));
    tick(&mut engine, 5.0);
    tick(&mut engine, 6.0);
    let recovered = errors(&mut engine, "errors");
    assert_eq!(recovered.len(), 1);
    let Value::Record(recovered) = &recovered[0] else { panic!("native Diagnostic") };
    assert_eq!(
        recovered.get("code"),
        Some(&Value::text("R7004")),
        "ordinary replacement data must create this owner's first child world after rejected source capability input"
    );
    assert_eq!(
        recovered.get("time"),
        Some(&Value::Time(5.0)),
        "the first real child mount runs when the parameters become valid"
    );
}

#[test]
fn live_embedded_data_samples_run_at_their_real_deadline() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $zero: number = 0, $result: number = 0 }\n  data.binding: { $feed = items(label: \"native\") }\n  logic.when($feed.status == ready and count($feed.value) == 1): set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let sample = "sample items\n  value: [$arguments.label]\n  delay: 10ms\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", ONE),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/contract.dsn", "data items(label: text): list<text>\n"),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
        ("embedded/acme/widget@0.1.0/samples/items.dsn", sample),
    ]);
    let first = tick(&mut engine, 3.0);
    assert_eq!(first.schedule.due, Some(13.0), "the child Launch at3 schedules its actual sample at13");
    tick(&mut engine, 4.0);
    assert!(
        errors(&mut engine, "errors").is_empty(),
        "a native contract source must not be rejected as unsupported"
    );
    tick(&mut engine, 12.0);
    assert!(errors(&mut engine, "errors").is_empty(), "the sample's actual delay must be retained");
    tick(&mut engine, 13.0);
    assert!(
        errors(&mut engine, "errors").is_empty(),
        "the host readout notification waits for the next frame"
    );
    tick(&mut engine, 14.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(found.len(), 1);
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(
        found.get("code"),
        Some(&Value::text("R7004")),
        "a real source ready transition must run its native watcher"
    );
    assert_eq!(found.get("time"), Some(&Value::Time(13.0)));
}

#[test]
fn live_embedded_data_and_status_overrides_belong_to_each_child_world() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  layout.flow: horizontal\n  state.derived: { $first: list<desen::Diagnostic> = @first.structure.package.diagnostics, $second: list<desen::Diagnostic> = @second.structure.package.diagnostics }\n\n  thing first\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.data: { items: [7] }\n\n  thing second\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.data: { items: [7] }\n    structure.package.statuses: { items: loading }\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $zero: number = 0, $result: number = 0 }\n  data.binding: { $feed = items() }\n  logic.when($feed.status == ready and $feed.value[0] == 7): set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/contract.dsn", "data items(): list<number>\n"),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
        ("embedded/acme/widget@0.1.0/samples/items.dsn", "sample items\n  value: [1]\n  delay: 10ms\n"),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    assert!(errors(&mut engine, "first").is_empty());
    assert!(errors(&mut engine, "second").is_empty());
    tick(&mut engine, 13.0);
    tick(&mut engine, 14.0);
    let first = errors(&mut engine, "first");
    assert_eq!(first.len(), 1);
    let Value::Record(first) = &first[0] else { panic!("native Diagnostic") };
    assert_eq!(
        first.get("code"),
        Some(&Value::text("R7004")),
        "the first child reads its own typed data override after the retained delay"
    );
    assert_eq!(first.get("time"), Some(&Value::Time(13.0)));
    assert!(
        errors(&mut engine, "second").is_empty(),
        "the other child's forced loading plan cannot settle or inherit the first world's override delivery"
    );
}

#[test]
fn live_embedded_action_samples_observe_actual_arguments_in_native_response_tasks() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $h: handle<text>?, $zero: number = 0, $result: number = 0 }\n  lifecycle.mount: set $h = invoke echo(label: \"actual\")\n  network.response($h): if event.status == success and event.result == \"actual\" then set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", ONE),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/contract.dsn", "action echo(label: text): text\n"),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
        (
            "embedded/acme/widget@0.1.0/samples/echo.dsn",
            "sample echo\n  result: $arguments.label\n  delay: 10ms\n",
        ),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    assert!(errors(&mut engine, "errors").is_empty());
    tick(&mut engine, 13.0);
    tick(&mut engine, 14.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(found.len(), 1);
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(
        found.get("code"),
        Some(&Value::text("R7004")),
        "the actual sampled result must pass through native handle response dispatch"
    );
    assert_eq!(found.get("time"), Some(&Value::Time(13.0)));
}

#[test]
fn live_sample_option_updates_feed_new_requests_without_resetting_local_state() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $stage: number = 0 }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  interaction.keyboard.key(\"g\"): set $stage = 1\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.parameters: { step: $stage }\n    structure.package.data: { items: $stage == 0 ? [1] : [7] }\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  structure.parameters: { $step: number = 0 }\n  state.local: { $saved: number = $step, $zero: number = 0, $result: number = 0 }\n  data.binding: { $feed = items(step: $step) }\n  logic.when($feed.status == ready and $feed.value[0] == 7 and $saved == 0): set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/contract.dsn", "data items(step: number): list<number>\n"),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
        ("embedded/acme/widget@0.1.0/samples/items.dsn", "sample items\n  value: [99]\n  delay: 10ms\n"),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 13.0);
    tick(&mut engine, 14.0);
    assert!(errors(&mut engine, "errors").is_empty());
    engine.send(key(20.0, 1, "g", false));
    tick(&mut engine, 20.0);
    tick(&mut engine, 21.0);
    tick(&mut engine, 29.0);
    assert!(
        errors(&mut engine, "errors").is_empty(),
        "changed data still retains the new request's declared delay"
    );
    tick(&mut engine, 30.0);
    tick(&mut engine, 31.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(found.len(), 1);
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(
        found.get("code"),
        Some(&Value::text("R7004")),
        "the second request must read the new override while the same native world's local state stays initialized under step0"
    );
    assert_eq!(found.get("time"), Some(&Value::Time(30.0)));
}

#[test]
fn rejected_replacement_options_keep_the_last_accepted_child_environment() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $stage: number = 0 }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  interaction.keyboard.key(\"g\"): increment $stage\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.parameters: { phase: $stage == 1 ? self : $stage }\n    structure.package.environment: { viewport: { width: ($stage + 1) * 10, height: 40 } }\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  structure.parameters: { $phase: number = 0 }\n  state.local: { $seen: number = 0, $zero: number = 0, $result: number = 0 }\n  logic.when(self.responsive.viewport.width == 20): set $seen = 1\n  logic.when($phase == 2 and $seen == 0): set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    assert!(errors(&mut engine, "errors").is_empty());
    engine.send(key(5.0, 1, "g", false));
    tick(&mut engine, 5.0);
    tick(&mut engine, 6.0);
    assert!(errors(&mut engine, "errors").iter().any(
        |value| matches!(value, Value::Record(record) if record.get("code") == Some(&Value::text("R7006")))
    ));
    engine.send(key(7.0, 2, "g", false));
    tick(&mut engine, 7.0);
    tick(&mut engine, 8.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(found.len(), 1);
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(
        found.get("code"),
        Some(&Value::text("R7004")),
        "an invalid replacement must not deliver its width20 environment and mutate the preserved native world's local state"
    );
    assert_eq!(found.get("time"), Some(&Value::Time(7.0)));
}

#[test]
fn live_sample_invoked_notices_use_real_arguments_and_next_frame_bubbling() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $received: number = 0 }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  structure.package.invoked: if event.member == \"echo\" and event.arguments.label == \"actual\" then increment $received\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $h: handle<text>?, $zero: number = 0, $result: number = 0 }\n  lifecycle.mount: set $h = invoke echo(label: \"actual\")\n  network.response($h): if event.status == success and event.result == \"actual\" then set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/contract.dsn", "action echo(label: text): text\n"),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
        (
            "embedded/acme/widget@0.1.0/samples/echo.dsn",
            "sample echo\n  result: $arguments.label\n  delay: 10ms\n",
        ),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    let identity = root_identity(&engine);
    assert_eq!(engine.state(&identity, "received"), Some(Value::Number(0.0)));
    assert!(
        errors(&mut engine, "errors").is_empty(),
        "the honest semantic prefix must already run real sampled child worlds"
    );
    tick(&mut engine, 13.0);
    assert_eq!(
        engine.state(&identity, "received"),
        Some(Value::Number(0.0)),
        "a source notification cannot run in the frame that produced the answer"
    );
    tick(&mut engine, 14.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(found.len(), 1);
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(
        found.get("code"),
        Some(&Value::text("R7004")),
        "the source must have answered through its real native callback, even though that subscriber transaction failed"
    );
    assert_eq!(found.get("time"), Some(&Value::Time(13.0)));
    assert_eq!(
        engine.state(&identity, "received"),
        Some(Value::Number(1.0)),
        "the next-frame notice carries the actual typed request arguments and bubbles from the source owner to its ordinary ancestor"
    );
    tick(&mut engine, 15.0);
    assert_eq!(
        engine.state(&identity, "received"),
        Some(Value::Number(1.0)),
        "one answered request emits one invocation notice"
    );
}

#[test]
fn denied_native_system_requests_notify_the_host_with_the_actual_path_and_arguments() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $received: number = 0, $all: number = 0 }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  structure.package.requested: [increment $all, if event.request == system.file.open and event.arguments.multiple == false then increment $received]\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $h: handle<list<file>>?, $zero: number = 0, $result: number = 0 }\n  lifecycle.create: [set $h = invoke system.file.open(multiple: true, accept: [\"text/plain\"]), set $result = 1 / $zero]\n  lifecycle.mount: set $h = invoke system.file.open(multiple: false, accept: [\"text/plain\"])\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let identity = root_identity(&engine);
    assert_eq!(
        engine.state(&identity, "received"),
        Some(Value::Number(0.0)),
        "requests notify on the next host frame"
    );
    tick(&mut engine, 4.0);
    let found = errors(&mut engine, "errors");
    assert!(found.iter().any(|value| matches!(value, Value::Record(record) if record.get("code") == Some(&Value::text("R7102")))), "the prefix must have executed the real denied system request");
    assert_eq!(
        engine.state(&identity, "received"),
        Some(Value::Number(1.0)),
        "deny still emits the real prepared system path/arguments through ordinary bubbling"
    );
    assert_eq!(
        engine.state(&identity, "all"),
        Some(Value::Number(1.0)),
        "a requested notice created by the failed create transaction must roll back with its operation"
    );
    tick(&mut engine, 5.0);
    assert_eq!(engine.state(&identity, "received"), Some(Value::Number(1.0)));
}

#[test]
fn native_bottom_navigation_back_notifies_its_actual_source_owner() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $received: number = 0 }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  structure.package.requested: if event.request == navigation.back then increment $received\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $zero: number = 0, $result: number = 0 }\n  lifecycle.create: set $result = 1 / $zero\n  lifecycle.mount: navigate back\n  navigation.transition: instant\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    let identity = root_identity(&engine);
    assert!(errors(&mut engine, "errors").iter().any(|value| matches!(value, Value::Record(record) if record.get("code") == Some(&Value::text("R7004")))), "the native source must really run its independent create handler");
    assert_eq!(
        engine.state(&identity, "received"),
        Some(Value::Number(1.0)),
        "a real back at the native source stack bottom emits navigation.back instead of navigating the parent"
    );
}

#[test]
fn active_data_override_replans_the_existing_request_without_restarting_its_delay() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $stage: number = 0 }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  interaction.keyboard.key(\"g\"): set $stage = 1\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.data: { items: $stage == 0 ? [1] : [7] }\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $zero: number = 0, $result: number = 0 }\n  data.binding: { $feed = items() }\n  logic.when($feed.status == ready and $feed.value[0] == 7): set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/contract.dsn", "data items(): list<number>\n"),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
        ("embedded/acme/widget@0.1.0/samples/items.dsn", "sample items\n  value: [99]\n  delay: 100ms\n"),
    ]);
    let first = tick(&mut engine, 3.0);
    assert_eq!(first.schedule.due, Some(103.0));
    tick(&mut engine, 4.0);
    assert!(errors(&mut engine, "errors").is_empty());
    engine.send(key(20.0, 1, "g", false));
    tick(&mut engine, 20.0);
    tick(&mut engine, 21.0);
    assert!(errors(&mut engine, "errors").is_empty());
    tick(&mut engine, 102.0);
    assert!(errors(&mut engine, "errors").is_empty());
    tick(&mut engine, 103.0);
    tick(&mut engine, 104.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(found.len(), 1);
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(
        found.get("code"),
        Some(&Value::text("R7004")),
        "the original active data request must answer with the new override"
    );
    assert_eq!(
        found.get("time"),
        Some(&Value::Time(103.0)),
        "the original request deadline remains103, not a new request at120"
    );
}

#[test]
fn active_held_action_resumes_with_its_original_evaluated_sample_clock() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $ready: boolean = false }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n  interaction.keyboard.key(\"g\"): set $ready = true\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.statuses: { stamp: $ready ? success : pending }\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $h: handle<time>?, $zero: number = 0, $result: number = 0 }\n  lifecycle.mount: set $h = invoke stamp()\n  network.response($h): if event.status == success and event.result == time(\"1970-01-01T00:00:00.003Z\") then set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/contract.dsn", "action stamp(): time\n"),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
        ("embedded/acme/widget@0.1.0/samples/stamp.dsn", "sample stamp\n  result: now()\n  delay: 10ms\n"),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    assert!(errors(&mut engine, "errors").is_empty());
    engine.send(key(20.0, 1, "g", false));
    tick(&mut engine, 20.0);
    tick(&mut engine, 21.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(found.len(), 1);
    let Value::Record(found) = &found[0] else { panic!("native Diagnostic") };
    assert_eq!(
        found.get("code"),
        Some(&Value::text("R7004")),
        "resuming the same plan must use the real request-time sample value, not evaluate now again at20"
    );
    assert_eq!(
        found.get("time"),
        Some(&Value::Time(20.0)),
        "an elapsed held deadline becomes answerable at the actual configuration task"
    );
}

#[test]
fn active_sample_progress_keeps_the_same_handle_across_hold_and_resume() {
    let source = "thing s\n  geometry.size: 200\n  state.local: { $h: handle<text>? }\n  state.derived: { $proof = self.data.package.files[\"proof.bin\"], $progress = $h == none ? none : $h.progress }\n  lifecycle.mount: match $proof { file: set $h = invoke upload(file: $proof), _: [] }\n";
    let package = crate::compile::tests::package_of(&[
        (
            "package.dsn",
            "desen 1\n\npackage test/progress\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: s\n",
        ),
        ("screens/s.dsn", source),
        ("contract.dsn", "action upload(file: file): text\n  progress: true\n"),
        ("samples/upload.dsn", "sample upload\n  result: \"done\"\n  delay: 400ms\n"),
    ]);
    let pending = crate::runtime::SampleOptions {
        data: crate::value::Record::new(),
        statuses: [(std::rc::Rc::from("upload"), Value::symbol("pending"))].into_iter().collect(),
    };
    let mut running = crate::engine::running::Running::for_samples(&package, pending.clone()).unwrap();
    running.runtime_mut().set_package_files(vec![("proof.bin".into(), vec![b'x'])]);
    let mut engine = Engine::with_program(Box::new(running));
    engine.send(launch(2.0, 400.0, 300.0));
    tick(&mut engine, 3.0);
    let handle = engine.state("screens/s.dsn#s", "h").expect("actual handle");
    assert!(matches!(&handle, Value::Handle(_)));
    engine.set_source_samples(crate::runtime::SampleOptions::default());
    tick(&mut engine, 20.0);
    assert_eq!(
        engine.state("screens/s.dsn#s", "h"),
        Some(handle.clone()),
        "reconfiguration must keep the real existing handle/ledger owner"
    );
    assert_eq!(engine.state("screens/s.dsn#s", "progress"), Some(Value::Number(0.045)));
    engine.set_source_samples(pending);
    tick(&mut engine, 40.0);
    assert_eq!(
        engine.state("screens/s.dsn#s", "progress"),
        Some(Value::Number(0.045)),
        "held work does not synthesize progress frames"
    );
    engine.set_source_samples(crate::runtime::SampleOptions::default());
    tick(&mut engine, 60.0);
    assert_eq!(engine.state("screens/s.dsn#s", "h"), Some(handle));
    assert_eq!(
        engine.state("screens/s.dsn#s", "progress"),
        Some(Value::Number(0.145)),
        "resumed progress uses original began2 and delay400"
    );
}

#[test]
fn active_sample_stream_resume_keeps_its_real_chunk_cursor() {
    let source = "thing s\n  geometry.size: 200\n  state.local: { $h: handle<stream<{ text: text }>>?, $seen: list<text> = [] }\n  lifecycle.mount: set $h = invoke words()\n  network.stream($h): add event.text to $seen\n";
    let package = crate::compile::tests::package_of(&[
        (
            "package.dsn",
            "desen 1\n\npackage test/stream-replan\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: s\n",
        ),
        ("screens/s.dsn", source),
        ("contract.dsn", "action words(): stream<{ text: text }>\n"),
        (
            "samples/words.dsn",
            "sample words\n  chunks: [{ text: \"one\" }, { text: \"two\" }, { text: \"three\" }]\n  delay: 10ms\n  interval: 10ms\n",
        ),
    ]);
    let running =
        crate::engine::running::Running::for_samples(&package, crate::runtime::SampleOptions::default())
            .unwrap();
    let mut engine = Engine::with_program(Box::new(running));
    engine.send(launch(2.0, 400.0, 300.0));
    tick(&mut engine, 3.0);
    tick(&mut engine, 13.0);
    let handle = engine.state("screens/s.dsn#s", "h").expect("actual stream handle");
    assert_eq!(engine.state("screens/s.dsn#s", "seen"), Some(Value::list(vec![Value::text("one")])));
    engine.set_source_samples(crate::runtime::SampleOptions {
        data: crate::value::Record::new(),
        statuses: [(std::rc::Rc::from("words"), Value::symbol("pending"))].into_iter().collect(),
    });
    tick(&mut engine, 20.0);
    tick(&mut engine, 35.0);
    assert_eq!(
        engine.state("screens/s.dsn#s", "seen"),
        Some(Value::list(vec![Value::text("one")])),
        "the actual active plan is held before its next chunk at22"
    );
    engine.set_source_samples(crate::runtime::SampleOptions::default());
    tick(&mut engine, 40.0);
    assert_eq!(
        engine.state("screens/s.dsn#s", "seen"),
        Some(Value::list(vec![Value::text("one"), Value::text("two")])),
        "resume must use the existing delivered cursor, never replay chunk one"
    );
    tick(&mut engine, 50.0);
    assert_eq!(
        engine.state("screens/s.dsn#s", "seen"),
        Some(Value::list(vec![Value::text("one"), Value::text("two"), Value::text("three")]))
    );
    assert_eq!(engine.state("screens/s.dsn#s", "h"), Some(handle));
}

#[test]
fn embedded_system_requests_use_the_parent_ledger_without_colliding_with_local_handles() {
    let app = manifest("test/app", Some("app"), "");
    let left = manifest("acme/left", Some("inner"), "");
    let right = manifest("acme/right", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $h: handle<any>?, $seen: text = \"\" }\n  state.derived: { $left: list<desen::Diagnostic> = @left.structure.package.diagnostics, $right: list<desen::Diagnostic> = @right.structure.package.diagnostics }\n  lifecycle.mount: set $h = invoke system.store.read(store: \"root-cap\")\n  network.response($h): if event.status == success then set $seen = \"{event.result}\"\n\n  thing left\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/left@0.1.0\"\n    structure.package.system: allow\n\n  thing right\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/right@0.1.0\"\n    structure.package.system: allow\n";
    let child = |cap: &str| {
        format!(
            "page inner\n\nthing inner\n  structure.screen: true\n  state.local: {{ $h: handle<any>?, $zero: number = 0, $result: number = 0 }}\n  lifecycle.mount: set $h = invoke system.store.read(store: \"{cap}\")\n  network.response($h): if event.status == success and event.result == \"{cap}\" then set $result = 1 / $zero\n  content.text.value: \"{{$result}}\"\n"
        )
    };
    let left_source = child("left-cap");
    let right_source = child("right-cap");
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/left@0.1.0/package.dsn", &left),
        ("embedded/acme/left@0.1.0/pages/inner.dsn", &left_source),
        ("embedded/acme/right@0.1.0/package.dsn", &right),
        ("embedded/acme/right@0.1.0/pages/inner.dsn", &right_source),
    ]);
    let out = tick(&mut engine, 3.0);
    let ids: std::collections::BTreeMap<_, _> = out
        .requests
        .iter()
        .filter_map(|request| match request {
            desen_frame::Request::Store {
                id,
                store: Some(store),
                operation: desen_frame::StoreOperation::Read,
                ..
            } => Some((store.as_str(), *id)),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 3, "root and two real source requests must all reach the shell");
    assert_eq!(
        ids.values().copied().collect::<std::collections::BTreeSet<_>>().len(),
        3,
        "both children use native h1; their parent transport identities must be distinct from root h1"
    );
    for (cap, at) in [("root-cap", 10.0), ("left-cap", 20.0)] {
        engine.send(Message {
            t: at,
            body: MessageBody::Data(desen_frame::DataReply {
                request: ids[cap],
                part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::Text(cap.into()) },
            }),
        });
        tick(&mut engine, at);
        tick(&mut engine, at + 1.0);
    }
    let root = root_identity(&engine);
    assert_eq!(engine.state(&root, "seen"), Some(Value::text("root-cap")));
    assert_eq!(errors(&mut engine, "left").len(), 1, "the reply must reach its actual child handle");
    assert!(
        errors(&mut engine, "right").is_empty(),
        "a sibling with the same local h1 cannot receive that reply"
    );
    engine.send(Message {
        t: 30.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: ids["right-cap"],
            part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::Text("right-cap".into()) },
        }),
    });
    tick(&mut engine, 30.0);
    tick(&mut engine, 31.0);
    assert_eq!(errors(&mut engine, "right").len(), 1);
}

#[test]
fn embedded_native_cancel_uses_the_original_parent_transport_identity() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.system: allow\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $h: handle<any>?, $trigger: handle<any>?, $zero: number = 0, $result: number = 0 }\n  lifecycle.mount: [set $h = invoke system.store.read(store: \"cancel-cap\"), set $trigger = invoke system.store.read(store: \"cancel-trigger\")]\n  network.response($trigger): if event.status == success then cancel $h\n  network.response($h): if event.status == cancelled then set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let out = tick(&mut engine, 3.0);
    let ids: std::collections::BTreeMap<_, _> = out
        .requests
        .iter()
        .filter_map(|request| match request {
            desen_frame::Request::Store {
                id,
                store: Some(store),
                operation: desen_frame::StoreOperation::Read,
                ..
            } => Some((store.as_str(), *id)),
            _ => None,
        })
        .collect();
    let request = *ids.get("cancel-cap").expect("real forwarded store request");
    let trigger = *ids.get("cancel-trigger").expect("real forwarded trigger request");
    assert_ne!(request, trigger, "both actual child requests keep distinct parent transport identities");
    engine.send(Message {
        t: 13.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: trigger,
            part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::None },
        }),
    });
    let out = tick(&mut engine, 13.0);
    assert!(
        out.requests.contains(&desen_frame::Request::RequestCancel { id: request }),
        "native child cancellation must cancel the matching parent transport operation"
    );
    tick(&mut engine, 14.0);
    assert_eq!(errors(&mut engine, "errors").len(), 1);
    engine.send(Message {
        t: 20.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request,
            part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::Text("late".into()) },
        }),
    });
    tick(&mut engine, 20.0);
    tick(&mut engine, 21.0);
    assert!(
        errors(&mut engine, "errors").is_empty(),
        "the late result cannot reopen a cancelled child handle"
    );
}

#[test]
fn a_retired_source_generation_cannot_deliver_into_a_new_mount_local_h1() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  state.local: { $shown: boolean = true }\n  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics ?? [] }\n  interaction.keyboard.key(\"g\"): toggle $shown\n  interaction.keyboard.key(\"h\"): toggle $shown\n\n  thing preview\n    existence.mounted: $shown\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.system: allow\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $h: handle<any>?, $zero: number = 0, $result: number = 0 }\n  lifecycle.mount: set $h = invoke system.store.read(store: \"mount-cap\")\n  network.response($h): if event.status == success then set $result = 1 / $zero\n  content.text.value: \"{$result}\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let out = tick(&mut engine, 3.0);
    let old = out
        .requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::Store { id, .. } => Some(*id),
            _ => None,
        })
        .expect("first real child request");
    engine.send(key(10.0, 1, "g", false));
    let retired = tick(&mut engine, 10.0);
    assert!(retired.requests.contains(&desen_frame::Request::RequestCancel { id: old }));
    engine.send(key(20.0, 2, "h", false));
    let mounted = tick(&mut engine, 20.0);
    let new = mounted
        .requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::Store { id, .. } => Some(*id),
            _ => None,
        })
        .expect("new source's actual h1");
    assert_ne!(old, new, "parent identity must not restart with a new source generation");
    engine.send(Message {
        t: 21.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: old,
            part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::None },
        }),
    });
    tick(&mut engine, 21.0);
    tick(&mut engine, 22.0);
    assert!(errors(&mut engine, "errors").is_empty());
    engine.send(Message {
        t: 30.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: new,
            part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::None },
        }),
    });
    tick(&mut engine, 30.0);
    tick(&mut engine, 31.0);
    assert_eq!(errors(&mut engine, "errors").len(), 1);
}

#[test]
fn forwarded_file_replies_keep_the_child_file_custody_and_actual_bytes() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.system: allow\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  state.local: { $h: handle<any>? }\n  lifecycle.mount: set $h = invoke system.store.read(store: \"file-cap\")\n  network.response($h): if event.status == success then [let $file = event.result, match $file { file: invoke system.store.write(store: \"file-cap\", revision: \"r1\", files: { \"copy.bin\": $file }), _: [] }]\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let out = tick(&mut engine, 3.0);
    let id = out
        .requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::Store { id, .. } => Some(*id),
            _ => None,
        })
        .expect("actual child file read");
    let file = desen_frame::File {
        reference: 41,
        name: "proof.bin".into(),
        mime_type: "application/octet-stream".into(),
        size: 5,
        bytes: Some(b"proof".to_vec()),
    };
    engine.send(Message {
        t: 10.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: id,
            part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::File(file) },
        }),
    });
    let out = tick(&mut engine, 10.0);
    let files = out
        .requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::Store { operation: desen_frame::StoreOperation::Write, files, .. } => {
                Some(files)
            }
            _ => None,
        })
        .expect("the actual File result must be usable by its owning child native store writer");
    assert_eq!(files, &vec![desen_frame::StoreFile { path: "copy.bin".into(), bytes: b"proof".to_vec() }]);
}

#[test]
fn a_real_source_pointer_uses_the_content_viewport_and_native_gesture_chain() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $captured: number = 0, $bubbled: number = 0 }\n  events.capture.interaction.pointer.press: increment $captured\n  interaction.pointer.press: increment $bubbled\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    layout.distribution.padding: 5\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.system: allow\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 70\n  geometry.size.height: 30\n  state.local: { $h: handle<list<file>>? }\n  state.derived: { $clock = now(500ms) }\n  content.text.value: $clock >= time(\"1970-01-01T00:00:00.500Z\") ? \"after\" : \"before\"\n  interaction.pointer.press: if event.position(local).x == 5 and event.position(local).y == 5 then set $h = invoke system.file.open()\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let preview = engine.find(&format!("{root}/preview")).expect("actual source owner");
    let bounds = engine.bounds(preview).expect("settled real source bounds");
    engine.send(pointer(20.0, 1, PointerPhase::Down, (bounds.x + 10.0) as f32, (bounds.y + 10.0) as f32));
    let out = tick(&mut engine, 20.0);
    assert!(
        out.requests.iter().any(|request| matches!(request, desen_frame::Request::FileOpen { .. })),
        "the actual input is five pixels into the authored content viewport; the child native action must retain real press activation"
    );
    assert_eq!(engine.state(&root, "captured"), Some(Value::Number(1.0)));
    assert_eq!(engine.state(&root, "bubbled"), Some(Value::Number(1.0)));

    // Run the real caller between frames: the child keeps its native
    // frame-start clock snapshot until its next normal frame consumes it.
    let message = pointer(20.5, 2, PointerPhase::Move, (bounds.x + 10.0) as f32, (bounds.y + 10.0) as f32);
    let MessageBody::Input(input) = message.body else { panic!("native pointer fixture") };
    let mut between_frames = desen_frame::TickOutput::default();
    engine.input_task(input, &[2], 20.5, None, &mut between_frames);
    assert!(between_frames.diagnostics.is_empty(), "{:#?}", between_frames.diagnostics);
    let owner = *engine.source_contacts.get(&1).expect("the real contact retains its source generation");

    // These are disjoint Engine-owned allocations, not Runtime World or
    // whole-engine bytes. Existing container bounds use actual ownership.
    use crate::base::bytes::Count;
    use std::mem::size_of;
    let contacts = engine.source_contacts.len();
    assert!(contacts > 0);
    let least =
        Count::Least.map(contacts, size_of::<u64>(), size_of::<crate::runtime::library_live::SourceOwner>());
    let most =
        Count::Most.map(contacts, size_of::<u64>(), size_of::<crate::runtime::library_live::SourceOwner>());
    let before = desen_counting_allocator::held();
    drop(std::mem::take(&mut engine.source_contacts));
    let freed =
        usize::try_from(before - desen_counting_allocator::held()).expect("actual contact release bytes");
    assert!(
        freed > 0 && least <= freed && freed <= most,
        "actual contact nodes: {least} <= {freed} <= {most}"
    );
    assert!(engine.source_contacts.is_empty());

    let child = engine.embedded.input_engine_mut(owner).expect("the same native child generation");
    let (timers, _, _) = child.source_clocks.as_ref().expect("the native between-frame snapshot");
    assert!(!timers.is_empty(), "the actual authored now(500ms) reader must retain a snapshot");
    let clock_bytes = timers.capacity() * size_of::<crate::runtime::ClockTimer>();
    let before = desen_counting_allocator::held();
    drop(child.source_clocks.take());
    let freed =
        usize::try_from(before - desen_counting_allocator::held()).expect("actual snapshot release bytes");
    assert_eq!(freed, clock_bytes, "ClockTimer is Copy; only this exact Vec buffer is owned here");
    assert!(child.source_clocks.is_none());
}

#[test]
fn source_pointer_capture_stop_blocks_child_dispatch_and_the_host_bubble() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $blocked: boolean = false, $captured: number = 0, $bubbled: number = 0 }\n  events.capture.interaction.pointer.press: [increment $captured, if $blocked then stop]\n  interaction.pointer.press: increment $bubbled\n  interaction.keyboard.key(\"g\"): set $blocked = true\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.system: allow\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  state.local: { $h: handle<list<file>>? }\n  interaction.pointer.press: set $h = invoke system.file.open()\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let preview = engine.find(&format!("{root}/preview")).expect("actual source owner");
    let bounds = engine.bounds(preview).expect("settled source bounds");
    let (x, y) = ((bounds.x + 5.0) as f32, (bounds.y + 5.0) as f32);
    engine.send(pointer(20.0, 1, PointerPhase::Down, x, y));
    let first = tick(&mut engine, 20.0);
    assert!(
        first.requests.iter().any(|request| matches!(request, desen_frame::Request::FileOpen { .. })),
        "prove the same real child dispatch works before the host capture stops it"
    );
    engine.send(pointer(21.0, 2, PointerPhase::Up, x, y));
    tick(&mut engine, 21.0);
    engine.send(key(30.0, 3, "g", false));
    tick(&mut engine, 30.0);
    engine.send(pointer(40.0, 4, PointerPhase::Down, x, y));
    let blocked = tick(&mut engine, 40.0);
    assert!(
        !blocked.requests.iter().any(|request| matches!(request, desen_frame::Request::FileOpen { .. })),
        "capture stop must prevent the child's native handler from invoking"
    );
    assert_eq!(engine.state(&root, "captured"), Some(Value::Number(2.0)));
    assert_eq!(
        engine.state(&root, "bubbled"),
        Some(Value::Number(1.0)),
        "the blocked press cannot reach the host bubble"
    );
}

#[test]
fn a_denied_source_pointer_request_still_notifies_with_its_actual_activation() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.requested: if event.request == system.file.open then copy \"actual denied press\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  state.local: { $h: handle<list<file>>? }\n  interaction.pointer.press: set $h = invoke system.file.open()\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let preview = engine.find(&format!("{root}/preview")).expect("actual source owner");
    let bounds = engine.bounds(preview).expect("settled source bounds");
    engine.send(pointer(20.0, 1, PointerPhase::Down, (bounds.x + 5.0) as f32, (bounds.y + 5.0) as f32));
    let source_frame = tick(&mut engine, 20.0);
    assert!(
        !source_frame.requests.iter().any(|request| matches!(request, desen_frame::Request::FileOpen { .. })),
        "default deny must not call the shell picker"
    );
    assert!(
        !source_frame
            .requests
            .iter()
            .any(|request| matches!(request, desen_frame::Request::ClipboardWrite { .. })),
        "the source notice belongs to the next host frame"
    );
    let notice = tick(&mut engine, 21.0);
    assert!(
        notice
            .requests
            .contains(&desen_frame::Request::ClipboardWrite { text: "actual denied press".into() }),
        "requested inherits the real child input activation even when system policy denies the operation"
    );
}

#[test]
fn unchanged_embedded_options_reuse_validation_for_pure_and_file_aggregates_at_three_scales() {
    use crate::runtime::library_live::take_source_options_validation_work;
    let mut observed = Vec::new();
    for count in [1, 64, 4096] {
        let app = manifest("test/app", Some("app"), "");
        let source = manifest("acme/widget", Some("inner"), "");
        let entries = (0..count)
            .map(|index| format!("{{ index: {index}, file: $file }}"))
            .collect::<Vec<_>>()
            .join(", ");
        let payload = format!("[{entries}]");
        let host = r#"page app

thing app
  structure.screen: true
  state.local: { $file: any, $h: handle<any>?, $stage: number = 0, $emit: boolean = false }
  data.binding: { $hostFeed = hostItems() }
  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }
  lifecycle.mount: set $h = invoke system.store.read(store: "host-file")
  network.response($h): if event.status == success then set $file = event.result
  interaction.keyboard.key("g"): increment $stage
  interaction.keyboard.key("x"): [set $file = none, set $h = none]
  interaction.keyboard.key("e"): set $emit = true

  thing preview
    geometry.size.width: 80
    geometry.size.height: 40
    structure.package.source: "acme/widget@0.1.0"
    structure.package.system: allow
    structure.package.parameters: { value: $stage == 1 ? $h : PAYLOAD, emit: $emit }
    structure.package.data: { items: $stage == 2 ? $hostFeed : PAYLOAD }
"#
        .replace("PAYLOAD", &payload);
        let child = r#"page inner

thing inner
  structure.screen: true
  structure.parameters: { $value: any, $emit: boolean = false }
  state.local: { $saved: any }
  data.binding: { $feed = items() }
  logic.when($value, changes): if $value[0].file != none then set $saved = $value[0].file
  logic.when($emit): match $saved { file: invoke system.store.write(store: "child-file", revision: "r1", files: { "copy.bin": $saved }), _: [] }
  content.text.value: "ready"
"#;
        let mut engine = loaded(&[
            ("package.dsn", &app),
            ("contract.dsn", "data hostItems(): list<number>\n"),
            ("pages/app.dsn", &host),
            ("embedded/acme/widget@0.1.0/package.dsn", &source),
            ("embedded/acme/widget@0.1.0/contract.dsn", "data items(): list<any>\n"),
            ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
        ]);
        let first = tick(&mut engine, 3.0);
        let file_request = first
            .requests
            .iter()
            .find_map(|request| match request {
                desen_frame::Request::Store {
                    id,
                    store: Some(store),
                    operation: desen_frame::StoreOperation::Read,
                    ..
                } if store == "host-file" => Some(*id),
                _ => None,
            })
            .expect("real host file request");
        tick(&mut engine, 4.0);
        assert!(errors(&mut engine, "errors").is_empty(), "pure options must create the real native child");
        take_source_options_validation_work();
        for time in 5..13 {
            tick(&mut engine, f64::from(time));
        }
        let pure_work = take_source_options_validation_work();
        engine.send(Message {
            t: 30.0,
            body: MessageBody::Data(desen_frame::DataReply {
                request: file_request,
                part: desen_frame::DataPart::End {
                    value: desen_frame::ReplyValue::File(desen_frame::File {
                        reference: 91,
                        name: "proof.bin".into(),
                        mime_type: "application/octet-stream".into(),
                        size: 5,
                        bytes: Some(b"proof".to_vec()),
                    }),
                },
            }),
        });
        tick(&mut engine, 30.0);
        tick(&mut engine, 31.0);
        let root = root_identity(&engine);
        {
            let Some(Value::File(file)) = engine.state(&root, "file") else { panic!("actual File response") };
            assert_eq!(file.name(), "proof.bin");
            assert_eq!(file.bytes(), Some(b"proof".as_slice()));
        }
        assert!(errors(&mut engine, "errors").is_empty(), "File values may cross with their native custody");
        take_source_options_validation_work();
        for time in 32..40 {
            tick(&mut engine, f64::from(time));
        }
        let file_work = take_source_options_validation_work();
        engine.send(key(50.0, 1, "g", false));
        tick(&mut engine, 50.0);
        tick(&mut engine, 51.0);
        assert!(
            errors(&mut engine, "errors").iter().any(|value| matches!(value,
                Value::Record(record) if record.get("code") == Some(&Value::text("R7006"))
            )),
            "a newly changed real host Handle must still be rejected"
        );
        engine.send(key(52.0, 2, "g", false));
        tick(&mut engine, 52.0);
        tick(&mut engine, 53.0);
        assert!(
            errors(&mut engine, "errors").iter().any(|value| matches!(value,
                Value::Record(record) if record.get("code") == Some(&Value::text("R7006"))
            )),
            "a newly changed real host Source in data must still be rejected"
        );
        engine.send(key(54.0, 3, "g", false));
        tick(&mut engine, 54.0);
        tick(&mut engine, 55.0);
        assert!(
            errors(&mut engine, "errors").is_empty(),
            "valid accepted options recover after both rejections"
        );
        engine.send(key(56.0, 4, "x", false));
        tick(&mut engine, 56.0);
        tick(&mut engine, 57.0);
        assert_eq!(engine.state(&root, "file"), Some(Value::None));
        assert_eq!(engine.state(&root, "h"), Some(Value::None));
        engine.send(key(58.0, 5, "e", false));
        let out = tick(&mut engine, 58.0);
        let files = out
            .requests
            .iter()
            .find_map(|request| match request {
                desen_frame::Request::Store {
                    operation: desen_frame::StoreOperation::Write,
                    store: Some(store),
                    files,
                    ..
                } if store == "child-file" => Some(files),
                _ => None,
            })
            .expect("the real child retains its saved File after the parent releases both values");
        assert_eq!(
            files,
            &vec![desen_frame::StoreFile { path: "copy.bin".into(), bytes: b"proof".to_vec() }]
        );
        observed.push((count, pure_work, file_work));
    }
    // These count actual options entries and recursive crosses_world calls,
    // after every real custody/reconfiguration control at every scale ran.
    for (count, pure, files) in &observed {
        assert!(pure.0 > 0 && files.0 > 0, "the actual options boundary must be visited: {observed:?}");
        assert_eq!(
            pure.1, 0,
            "unchanged pure options must reuse accepted validation at scale{count}: {observed:?}"
        );
        assert_eq!(
            files.1, 0,
            "unchanged File aggregates must reuse accepted validation at scale{count}: {observed:?}"
        );
    }
}

#[test]
fn source_autofocus_transfers_the_single_window_focus_from_the_host() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n\n  thing own\n    geometry.size.width: 80\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n    interaction.focus.autofocus: true\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let preview = engine.find(&format!("{root}/preview")).expect("actual source mount");
    let owner = engine.embedded.owner(preview).expect("actual mounted generation");
    assert_eq!(
        engine.focused(),
        None,
        "the later real child autofocus replaces the host's autofocus in the same window"
    );
    let child = engine.embedded.input_engine_mut(owner).expect("same source generation");
    assert!(child.focused().is_some(), "the window focus is the native authored child target");
}

#[test]
fn a_source_focus_move_updates_host_focus_readers_before_the_host_bubble() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: { $hostFocused: boolean = true, $portalWithin: boolean = false }\n  interaction.pointer.press: [set $hostFocused = @own.interaction.focus.focused, set $portalWithin = @preview.interaction.focus.focus-within]\n\n  thing own\n    geometry.size.width: 80\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n    interaction.focus.autofocus: true\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  interaction.focus.focusable: true\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let own = engine.find(&format!("{root}/own")).expect("authored host focus target");
    assert_eq!(engine.focused(), Some(own));
    let preview = engine.find(&format!("{root}/preview")).expect("actual source mount");
    let bounds = engine.bounds(preview).expect("settled viewport");
    engine.send(pointer(20.0, 1, PointerPhase::Down, (bounds.x + 5.0) as f32, (bounds.y + 5.0) as f32));
    tick(&mut engine, 20.0);
    assert_eq!(
        engine.state(&root, "hostFocused"),
        Some(Value::Boolean(false)),
        "host bubble reads the focus move the child's native built-in already performed"
    );
    assert_eq!(
        engine.state(&root, "portalWithin"),
        Some(Value::Boolean(true)),
        "the portal and its host ancestors contain the real child focus"
    );
    assert_eq!(engine.focused(), None, "focus-within does not fabricate a focused portal");
}

#[test]
fn moving_focus_between_sources_clears_the_previous_native_scope() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n\n  thing first\n    geometry.size.width: 80\n    geometry.size.height: 40\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n\n  thing second\n    geometry.size.width: 80\n    geometry.size.height: 40\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  interaction.focus.focusable: true\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let first = engine.find(&format!("{root}/first")).expect("first real mount");
    let second = engine.find(&format!("{root}/second")).expect("second real mount");
    let first_owner = engine.embedded.owner(first).expect("first generation");
    let second_owner = engine.embedded.owner(second).expect("second generation");
    let a = engine.bounds(first).expect("first actual bounds");
    let b = engine.bounds(second).expect("second actual bounds");
    engine.send(pointer(20.0, 1, PointerPhase::Down, (a.x + 5.0) as f32, (a.y + 5.0) as f32));
    tick(&mut engine, 20.0);
    assert!(engine.embedded.input_engine_mut(first_owner).expect("first source").focused().is_some());
    engine.send(pointer(21.0, 2, PointerPhase::Up, (a.x + 5.0) as f32, (a.y + 5.0) as f32));
    tick(&mut engine, 21.0);
    engine.send(pointer(30.0, 3, PointerPhase::Down, (b.x + 5.0) as f32, (b.y + 5.0) as f32));
    tick(&mut engine, 30.0);
    assert_eq!(
        engine.embedded.input_engine_mut(first_owner).expect("previous live source").focused(),
        None,
        "a live sibling retains its focus memory, but no active native focus or editing session"
    );
    assert!(engine.embedded.input_engine_mut(second_owner).expect("new live source").focused().is_some());
    assert_eq!(engine.focused(), None);
}

fn native_source_state(
    engine: &mut Engine,
    owner: crate::runtime::library_live::SourceOwner,
    name: &str,
) -> Option<Value> {
    let child = engine.embedded.input_engine_mut(owner).expect("the same actual native source generation");
    let root = child.pipeline().things().next().expect("actual source root");
    let identity = child.identity(root).expect("actual source identity");
    child.state(&identity, name)
}

#[test]
fn source_keyboard_dispatch_runs_between_the_host_capture_and_bubble() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $captured: number = 0, $bubbled: number = 0, $portalTarget: boolean = false }\n  events.capture.interaction.keyboard.key(\"x\"): increment $captured\n  interaction.keyboard.key(\"x\"): [increment $bubbled, set $portalTarget = event.target == @preview]\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n  state.local: { $pressed: number = 0 }\n  interaction.keyboard.key(\"x\"): increment $pressed\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let portal = engine.find(&format!("{root}/preview")).expect("actual source mount");
    let owner = engine.embedded.owner(portal).expect("actual source generation");
    engine.send(key(20.0, 1, "x", false));
    let out = tick(&mut engine, 20.0);
    assert_eq!(
        native_source_state(&mut engine, owner, "pressed"),
        Some(Value::Number(1.0)),
        "one actual window press reaches the focused source"
    );
    assert_eq!(engine.state(&root, "captured"), Some(Value::Number(1.0)));
    assert_eq!(engine.state(&root, "bubbled"), Some(Value::Number(1.0)));
    assert_eq!(engine.state(&root, "portalTarget"), Some(Value::Boolean(true)));
    assert!(out.inputs.iter().any(|result| result.id == 1 && result.consumed));
}

#[test]
fn a_key_release_returns_to_its_actual_press_scope_after_source_focus_moves() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n\n  thing first\n    geometry.size.width: 80\n    geometry.size.height: 40\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n\n  thing second\n    geometry.size.width: 80\n    geometry.size.height: 40\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  interaction.focus.focusable: true\n  state.local: { $released: number = 0 }\n  interaction.keyboard.key(\"x\", release): increment $released\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let first = engine.find(&format!("{root}/first")).expect("first real mount");
    let second = engine.find(&format!("{root}/second")).expect("second real mount");
    let a_owner = engine.embedded.owner(first).expect("first generation");
    let b_owner = engine.embedded.owner(second).expect("second generation");
    let a = engine.bounds(first).expect("first actual bounds");
    let b = engine.bounds(second).expect("second actual bounds");
    engine.send(pointer(20.0, 1, PointerPhase::Down, (a.x + 5.0) as f32, (a.y + 5.0) as f32));
    tick(&mut engine, 20.0);
    engine.send(pointer(21.0, 2, PointerPhase::Up, (a.x + 5.0) as f32, (a.y + 5.0) as f32));
    tick(&mut engine, 21.0);
    engine.send(key(22.0, 3, "x", false));
    tick(&mut engine, 22.0);
    engine.send(pointer(30.0, 4, PointerPhase::Down, (b.x + 5.0) as f32, (b.y + 5.0) as f32));
    tick(&mut engine, 30.0);
    engine.send(pointer(31.0, 5, PointerPhase::Up, (b.x + 5.0) as f32, (b.y + 5.0) as f32));
    tick(&mut engine, 31.0);
    let mut release = key(32.0, 6, "x", false);
    if let MessageBody::Input(Input { kind: InputKind::Key(key), .. }) = &mut release.body {
        key.kind = desen_frame::KeyPhase::Up;
    }
    engine.send(release);
    tick(&mut engine, 32.0);
    assert_eq!(
        native_source_state(&mut engine, a_owner, "released"),
        Some(Value::Number(1.0)),
        "the original press target is still mounted and receives its release"
    );
    assert_eq!(
        native_source_state(&mut engine, b_owner, "released"),
        Some(Value::Number(0.0)),
        "moving focus never fabricates a press or steals a valid release"
    );
}

#[test]
fn physical_space_held_in_the_host_arms_source_pan_and_escape_does_not_dispatch_a_key() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $escape: number = 0 }\n  interaction.keyboard.key(\"Escape\"): increment $escape\n  interaction.keyboard.key(\"Escape\", release): increment $escape\n\n  thing preview\n    geometry.size.width: 80\n    geometry.size.height: 40\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  scroll.scrollable: true\n  scroll.axis: both\n  scroll.pan.drag: [space]\n  scroll.pan.bounds: unbounded\n  state.local: { $spacePresses: number = 0 }\n  state.derived: { $offset = self.scroll.offset }\n  interaction.keyboard.key(\"Space\"): increment $spacePresses\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let portal = engine.find(&format!("{root}/preview")).expect("actual source mount");
    let owner = engine.embedded.owner(portal).expect("actual source generation");
    let b = engine.bounds(portal).expect("actual source bounds");
    let (x, y) = ((b.x + 10.0) as f32, (b.y + 10.0) as f32);
    engine.send(key(19.0, 1, "Space", false));
    tick(&mut engine, 19.0);
    engine.send(pointer(20.0, 2, PointerPhase::Down, x, y));
    tick(&mut engine, 20.0);
    engine.send(pointer(21.0, 3, PointerPhase::Move, x + 20.0, y));
    tick(&mut engine, 21.0);
    let Some(Value::Record(offset)) = native_source_state(&mut engine, owner, "offset") else {
        panic!("native source scroll offset")
    };
    assert_eq!(
        offset.get("x"),
        Some(&Value::Number(-20.0)),
        "the source sees the actual held Space without receiving a synthetic keydown"
    );
    assert_eq!(native_source_state(&mut engine, owner, "spacePresses"), Some(Value::Number(0.0)));
    engine.send(key(22.0, 4, "Escape", false));
    tick(&mut engine, 22.0);
    let mut release = key(23.0, 5, "Escape", false);
    if let MessageBody::Input(Input { kind: InputKind::Key(key), .. }) = &mut release.body {
        key.kind = desen_frame::KeyPhase::Up;
    }
    engine.send(release);
    tick(&mut engine, 23.0);
    assert_eq!(
        engine.state(&root, "escape"),
        Some(Value::Number(0.0)),
        "Escape cancelled an actual claimed source gesture; neither its press nor release is dispatched as a key"
    );
}

#[test]
fn shell_text_and_clipboard_paste_edit_the_focused_source_native_model() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing preview\n    geometry.size.width: 120\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.system: allow\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 120\n  geometry.size.height: 40\n  state.local: { $value: text = \"\" }\n  input.type: line\n  input.value: $value\n  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let portal = engine.find(&format!("{root}/preview")).expect("actual source mount");
    let owner = engine.embedded.owner(portal).expect("actual source generation");
    engine.send(text_event(20.0, 1, TextEvent::Insert { text: "hello".into() }));
    let typed = tick(&mut engine, 20.0);
    assert!(typed.inputs.iter().any(|result| result.id == 1 && result.consumed));
    engine.send(Message {
        t: 21.0,
        body: MessageBody::Input(Input {
            id: 2,
            kind: InputKind::Clipboard(desen_frame::ClipboardInput {
                command: desen_frame::ClipboardCommand::Paste,
                text: Some("!".into()),
                files: Vec::new(),
            }),
        }),
    });
    tick(&mut engine, 21.0);
    assert_eq!(
        native_source_state(&mut engine, owner, "value"),
        Some(Value::text("hello!")),
        "both real shell protocols reach the same native focused text model"
    );
}

#[test]
fn a_source_text_session_uses_the_actual_host_caret_and_updates_when_the_portal_moves() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: { $gap: number = 30 }\n  interaction.keyboard.key(\"m\"): set $gap = 50\n\n  thing spacer\n    geometry.size.width: 80\n    geometry.size.height: $gap\n\n  thing preview\n    geometry.size.width: 120\n    geometry.size.height: 40\n    layout.distribution.padding: 5\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 110\n  geometry.size.height: 30\n  state.local: { $value: text = \"native\" }\n  input.type: line\n  input.value: $value\n  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let opened = tick(&mut engine, 3.0);
    let sessions: Vec<_> = opened
        .requests
        .iter()
        .filter_map(|request| match request {
            desen_frame::Request::TextInput(session) => Some(session),
            _ => None,
        })
        .collect();
    assert_eq!(sessions.len(), 1, "one physical window opens the real source's native text session");
    let before = sessions[0].clone();
    assert_eq!(before.phase, desen_frame::TextInputPhase::Open);
    assert_eq!(before.value, "native");
    let root = root_identity(&engine);
    let portal = engine.find(&format!("{root}/preview")).expect("actual source mount");
    let previous = engine.bounds(portal).expect("settled host rectangle");
    assert!(
        before.caret.y >= (previous.y + 5.0) as f32 && before.caret.height > 0.0,
        "the IME anchor belongs to the real padded host viewport"
    );
    engine.send(key(20.0, 1, "m", false));
    let moved = tick(&mut engine, 20.0);
    let sessions: Vec<_> = moved
        .requests
        .iter()
        .filter_map(|request| match request {
            desen_frame::Request::TextInput(session) => Some(session),
            _ => None,
        })
        .collect();
    assert_eq!(sessions.len(), 1, "an unchanged child-local caret still moves in the actual physical window");
    assert_eq!(sessions[0].phase, desen_frame::TextInputPhase::Update);
    let current = engine.bounds(portal).expect("new real host rectangle");
    assert_eq!(current.y - previous.y, 20.0);
    assert!((sessions[0].caret.y - before.caret.y - (current.y - previous.y) as f32).abs() < 0.001);
    assert_eq!(sessions[0].value, before.value);
}

#[test]
fn changing_source_text_focus_closes_the_old_shell_session_before_opening_the_new_one() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n\n  thing first\n    geometry.size.width: 120\n    geometry.size.height: 40\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.parameters: { label: \"first\" }\n\n  thing second\n    geometry.size.width: 120\n    geometry.size.height: 40\n    appearance.fill.color: #FFFFFF\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.parameters: { label: \"second\" }\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 120\n  geometry.size.height: 40\n  structure.parameters: { $label: text = \"initial\" }\n  state.local: { $value: text = $label }\n  input.type: line\n  input.value: $value\n  interaction.focus.focusable: true\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let first = engine.find(&format!("{root}/first")).expect("first actual source");
    let second = engine.find(&format!("{root}/second")).expect("second actual source");
    let a = engine.bounds(first).expect("first actual bounds");
    let b = engine.bounds(second).expect("second actual bounds");
    engine.send(pointer(20.0, 1, PointerPhase::Down, (a.x + 5.0) as f32, (a.y + 5.0) as f32));
    let first = tick(&mut engine, 20.0);
    assert!(first.requests.iter().any(|request| matches!(request, desen_frame::Request::TextInput(session) if session.phase == desen_frame::TextInputPhase::Open && session.value == "first")));
    engine.send(pointer(21.0, 2, PointerPhase::Up, (a.x + 5.0) as f32, (a.y + 5.0) as f32));
    tick(&mut engine, 21.0);
    engine.send(pointer(30.0, 3, PointerPhase::Down, (b.x + 5.0) as f32, (b.y + 5.0) as f32));
    let second = tick(&mut engine, 30.0);
    let sessions: Vec<_> = second
        .requests
        .iter()
        .filter_map(|request| match request {
            desen_frame::Request::TextInput(session) => Some((session.phase, session.value.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        sessions,
        [(desen_frame::TextInputPhase::Close, "first"), (desen_frame::TextInputPhase::Open, "second")],
        "independent native child worlds share one ordered physical shell session"
    );
}

#[test]
fn hiding_the_focused_source_closes_its_real_shell_text_session() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $shown: boolean = true }\n  interaction.keyboard.key(\"h\"): set $shown = false\n\n  thing preview\n    existence.visible: $shown\n    geometry.size.width: 120\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 120\n  geometry.size.height: 40\n  state.local: { $value: text = \"actual\" }\n  input.type: line\n  input.value: $value\n  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let opened = tick(&mut engine, 3.0);
    assert!(opened.requests.iter().any(|request| matches!(request, desen_frame::Request::TextInput(session) if session.phase == desen_frame::TextInputPhase::Open)));
    engine.send(key(20.0, 1, "h", false));
    let closed = tick(&mut engine, 20.0);
    let sessions: Vec<_> = closed
        .requests
        .iter()
        .filter_map(|request| match request {
            desen_frame::Request::TextInput(session) => Some(session.phase),
            _ => None,
        })
        .collect();
    assert_eq!(sessions, [desen_frame::TextInputPhase::Close]);
    assert_eq!(engine.focused(), None);
}

fn native_source_focused_identity(
    engine: &mut Engine,
    owner: crate::runtime::library_live::SourceOwner,
) -> Option<String> {
    let child = engine.embedded.input_engine_mut(owner).expect("the actual source generation");
    child.focused().and_then(|thing| child.identity(thing)).map(|identity| identity.to_string())
}

#[test]
fn tab_replaces_a_portal_with_native_source_stops_in_depth_first_order() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n\n  thing before\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n    interaction.focus.autofocus: true\n    interaction.focus.focus-order: 0\n\n  thing preview\n    geometry.size.width: 120\n    geometry.size.height: 80\n    interaction.focus.focusable: true\n    interaction.focus.focus-order: 10\n    structure.package.source: \"acme/widget@0.1.0\"\n\n  thing after\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n    interaction.focus.focus-order: 20\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 120\n  geometry.size.height: 80\n  layout.flow: vertical\n\n  thing first\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n    interaction.focus.focus-order: 100\n\n  thing second\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n    interaction.focus.focus-order: -100\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let before = engine.find(&format!("{root}/before")).expect("authored first host stop");
    let after = engine.find(&format!("{root}/after")).expect("authored last host stop");
    let portal = engine.find(&format!("{root}/preview")).expect("actual source mount");
    let owner = engine.embedded.owner(portal).expect("actual source generation");
    assert_eq!(engine.focused(), Some(before));
    engine.send(key(20.0, 1, "Tab", false));
    tick(&mut engine, 20.0);
    assert!(
        native_source_focused_identity(&mut engine, owner)
            .is_some_and(|identity| identity.ends_with("/second")),
        "the portal is replaced by the first native source stop"
    );
    assert_eq!(engine.focused(), None, "a focusable portal is still replaced by its source stops");
    engine.send(key(21.0, 2, "Tab", false));
    tick(&mut engine, 21.0);
    assert!(
        native_source_focused_identity(&mut engine, owner)
            .is_some_and(|identity| identity.ends_with("/first")),
        "the complete source subtree precedes the next host sibling even when its focus-order is larger"
    );
    engine.send(key(22.0, 3, "Tab", false));
    tick(&mut engine, 22.0);
    assert_eq!(engine.focused(), Some(after));
    engine.send(key(23.0, 4, "Tab", false));
    tick(&mut engine, 23.0);
    assert_eq!(engine.focused(), Some(before));
    engine.send(key(24.0, 5, "Tab", true));
    tick(&mut engine, 24.0);
    assert_eq!(engine.focused(), Some(after));
    engine.send(key(25.0, 6, "Tab", true));
    tick(&mut engine, 25.0);
    assert!(
        native_source_focused_identity(&mut engine, owner)
            .is_some_and(|identity| identity.ends_with("/first")),
        "reverse traversal reenters the source's actual final stop"
    );
}

#[test]
fn a_host_focus_trap_contains_its_source_stops_and_host_members_in_one_cycle() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n\n  thing group\n    geometry.size.width: 120\n    geometry.size.height: 120\n    layout.flow: vertical\n    interaction.focus.focus-scope.trap: true\n\n    thing member\n      geometry.size.width: 120\n      geometry.size.height: 40\n      interaction.focus.focusable: true\n\n    thing preview\n      geometry.size.width: 120\n      geometry.size.height: 80\n      structure.package.source: \"acme/widget@0.1.0\"\n\n  thing outside\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 120\n  geometry.size.height: 80\n  layout.flow: vertical\n\n  thing first\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n    interaction.focus.autofocus: true\n\n  thing second\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let portal = engine.find(&format!("{root}/group/preview")).expect("actual nested source");
    let owner = engine.embedded.owner(portal).expect("actual source generation");
    let member = engine.find(&format!("{root}/group/member")).expect("authored host trap member");
    engine.send(key(20.0, 1, "Tab", false));
    tick(&mut engine, 20.0);
    assert!(
        native_source_focused_identity(&mut engine, owner)
            .is_some_and(|identity| identity.ends_with("/second"))
    );
    engine.send(key(21.0, 2, "Tab", false));
    tick(&mut engine, 21.0);
    assert_eq!(
        engine.focused(),
        Some(member),
        "the outer host trap wraps through its host member instead of a private source cycle"
    );
    engine.send(key(22.0, 3, "Tab", false));
    tick(&mut engine, 22.0);
    assert!(
        native_source_focused_identity(&mut engine, owner)
            .is_some_and(|identity| identity.ends_with("/first"))
    );
}

#[test]
fn a_roving_host_scope_leaves_as_one_stop_and_remembers_its_actual_source_member() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n\n  thing group\n    geometry.size.width: 120\n    geometry.size.height: 120\n    layout.flow: vertical\n    interaction.focus.focus-scope.navigation: horizontal-arrows\n    interaction.focus.focus-scope.entry: last-focused\n\n    thing own\n      geometry.size.width: 120\n      geometry.size.height: 40\n      interaction.focus.focusable: true\n\n    thing preview\n      geometry.size.width: 120\n      geometry.size.height: 80\n      appearance.fill.color: #FFFFFF\n      structure.package.source: \"acme/widget@0.1.0\"\n\n  thing outside\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n    interaction.focus.autofocus: true\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 120\n  geometry.size.height: 80\n  layout.flow: vertical\n\n  thing first\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n\n  thing second\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let portal = engine.find(&format!("{root}/group/preview")).expect("actual source mount");
    let owner = engine.embedded.owner(portal).expect("actual source generation");
    let outside = engine.find(&format!("{root}/outside")).expect("authored outside stop");
    let portal_bounds = engine.bounds(portal).expect("actual host viewport");
    let local = {
        let child = engine.embedded.input_engine_mut(owner).expect("actual source");
        let second = child
            .pipeline()
            .things()
            .find(|&thing| child.identity(thing).is_some_and(|identity| identity.ends_with("/second")))
            .expect("authored actual source member");
        child.bounds(second).expect("actual source member bounds")
    };
    let (x, y) = ((portal_bounds.x + local.x + 5.0) as f32, (portal_bounds.y + local.y + 5.0) as f32);
    engine.send(pointer(20.0, 1, PointerPhase::Down, x, y));
    tick(&mut engine, 20.0);
    engine.send(pointer(21.0, 2, PointerPhase::Up, x, y));
    tick(&mut engine, 21.0);
    assert!(
        native_source_focused_identity(&mut engine, owner)
            .is_some_and(|identity| identity.ends_with("/second"))
    );
    engine.send(key(22.0, 3, "Tab", false));
    tick(&mut engine, 22.0);
    assert_eq!(engine.focused(), Some(outside), "Tab leaves the complete outer roving scope");
    engine.send(key(23.0, 4, "Tab", true));
    tick(&mut engine, 23.0);
    assert!(
        native_source_focused_identity(&mut engine, owner)
            .is_some_and(|identity| identity.ends_with("/second")),
        "last-focused resolves the real member across the source boundary"
    );
}

#[test]
fn host_capture_prevent_blocks_tab_while_stop_keeps_the_native_source_builtin() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: { $blocked: boolean = true, $bubbles: number = 0 }\n  events.capture.interaction.keyboard.key(\"Tab\"): if $blocked then prevent else stop\n  interaction.keyboard.key(\"Tab\"): increment $bubbles\n  interaction.keyboard.key(\"g\"): set $blocked = false\n\n  thing preview\n    geometry.size.width: 120\n    geometry.size.height: 80\n    structure.package.source: \"acme/widget@0.1.0\"\n\n  thing after\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 120\n  geometry.size.height: 80\n  layout.flow: vertical\n\n  thing first\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n    interaction.focus.autofocus: true\n\n  thing second\n    geometry.size.width: 120\n    geometry.size.height: 40\n    interaction.focus.focusable: true\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let root = root_identity(&engine);
    let portal = engine.find(&format!("{root}/preview")).expect("actual source mount");
    let owner = engine.embedded.owner(portal).expect("actual source generation");
    let after = engine.find(&format!("{root}/after")).expect("authored next host stop");
    engine.send(key(20.0, 1, "Tab", false));
    tick(&mut engine, 20.0);
    assert!(
        native_source_focused_identity(&mut engine, owner)
            .is_some_and(|identity| identity.ends_with("/first")),
        "prevent cancels the single prepared native movement"
    );
    engine.send(key(21.0, 2, "g", false));
    tick(&mut engine, 21.0);
    engine.send(key(22.0, 3, "Tab", false));
    tick(&mut engine, 22.0);
    assert!(
        native_source_focused_identity(&mut engine, owner)
            .is_some_and(|identity| identity.ends_with("/second")),
        "capture stop ends dispatch but leaves the builtin enabled"
    );
    engine.send(key(23.0, 4, "Tab", false));
    tick(&mut engine, 23.0);
    assert_eq!(engine.focused(), Some(after));
    assert_eq!(
        engine.state(&root, "bubbles"),
        Some(Value::Number(1.0)),
        "only the prevented, unstopped dispatch reaches the host bubble"
    );
}

#[test]
fn a_moving_source_portal_routes_the_real_pointer_in_its_painted_content_space() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300

  thing preview
    geometry.position.x: 100
    geometry.position.y: 100
    geometry.size.width: 120
    geometry.size.height: 120
    layout.distribution.padding: 5
    appearance.fill.color: #FFFFFF
    motion.timeline: progress
    motion.timeline.progress.value: 0.5
    motion.animation.from: { geometry.position.x: 20, geometry.position.y: 20 }
    motion.animation.to: { geometry.position.x: 60, geometry.position.y: 60 }
    motion.animation.easing: linear
    structure.package.source: "acme/widget@0.1.0"
    structure.package.system: allow
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  geometry.size.width: 110
  geometry.size.height: 110
  state.local: { $x: number = 0, $y: number = 0, $h: handle<list<file>>? }
  interaction.pointer.press: [set $x = event.position(local).x, set $y = event.position(local).y, set $h = invoke system.file.open()]
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let first = tick(&mut engine, 3.0);
    assert!(first.diagnostics.is_empty(), "{:#?}", first.diagnostics);
    let root = root_identity(&engine);
    let portal = engine.find(&format!("{root}/preview")).expect("actual animated source owner");
    let owner = engine.embedded.owner(portal).expect("actual source generation");
    let settled = engine.bounds(portal).expect("settled source frame");
    assert_eq!((settled.x, settled.y), (100.0, 100.0));
    let painted = engine
        .pipeline
        .geometry()
        .painted_point(
            portal,
            crate::layout::Point::new(0.0, 0.0),
            scene::Space::Local,
            scene::Space::Viewport,
        )
        .expect("the actual emitted source frame");
    assert_eq!((painted.x, painted.y), (40.0, 40.0));
    engine.send(pointer(10.0, 1, PointerPhase::Down, 110.0, 110.0));
    let out = tick(&mut engine, 12.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    assert!(
        out.requests.iter().any(|request| matches!(request, Request::FileOpen { .. })),
        "the real child press keeps its native activation before coordinate assertions"
    );
    assert_eq!(
        native_source_state(&mut engine, owner, "x"),
        Some(Value::Number(65.0)),
        "the child receives110 minus painted40 minus the authored content inset5"
    );
    assert_eq!(native_source_state(&mut engine, owner, "y"), Some(Value::Number(65.0)));
    assert_eq!(engine.bounds(portal).expect("unchanged settled frame"), settled);
}

#[test]
fn a_source_caret_follows_portal_frame_motion_without_changing_settled_bounds() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $progress: number = 0 }
  interaction.keyboard.key("m"): set $progress = 0.5

  thing preview
    geometry.position.x: 100
    geometry.position.y: 100
    geometry.size.width: 120
    geometry.size.height: 120
    layout.distribution.padding: 5
    motion.timeline: progress
    motion.timeline.progress.value: $progress
    motion.animation.from: { geometry.position.x: 20, geometry.position.y: 20 }
    motion.animation.to: { geometry.position.x: 60, geometry.position.y: 60 }
    motion.animation.easing: linear
    structure.package.source: "acme/widget@0.1.0"
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  geometry.size.width: 110
  geometry.size.height: 110
  state.local: { $value: text = "native" }
  input.type: line
  input.value: $value
  interaction.focus.focusable: true
  interaction.focus.autofocus: true
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let opened = tick(&mut engine, 3.0);
    assert!(opened.diagnostics.is_empty(), "{:#?}", opened.diagnostics);
    let before = opened
        .requests
        .iter()
        .find_map(|request| match request {
            Request::TextInput(session) => Some(session.clone()),
            _ => None,
        })
        .expect("the actual child opens its physical text session");
    assert_eq!(before.phase, TextInputPhase::Open);
    assert_eq!(before.value, "native");
    let root = root_identity(&engine);
    let portal = engine.find(&format!("{root}/preview")).expect("actual source mount");
    let settled = engine.bounds(portal).expect("settled source frame");
    let initial = engine
        .pipeline
        .geometry()
        .painted_point(
            portal,
            crate::layout::Point::new(0.0, 0.0),
            scene::Space::Local,
            scene::Space::Viewport,
        )
        .expect("initial physical portal origin");
    assert_eq!((initial.x, initial.y), (20.0, 20.0));
    engine.send(key(10.0, 1, "m", false));
    let moved = tick(&mut engine, 12.0);
    assert!(moved.diagnostics.is_empty(), "{:#?}", moved.diagnostics);
    let current = engine
        .pipeline
        .geometry()
        .painted_point(
            portal,
            crate::layout::Point::new(0.0, 0.0),
            scene::Space::Local,
            scene::Space::Viewport,
        )
        .expect("moved physical portal origin");
    assert_eq!((current.x, current.y), (40.0, 40.0));
    assert_eq!(engine.bounds(portal).expect("settled frame after motion"), settled);
    let sessions: Vec<_> = moved
        .requests
        .iter()
        .filter_map(|request| match request {
            Request::TextInput(session) => Some(session),
            _ => None,
        })
        .collect();
    assert_eq!(sessions.len(), 1, "unchanged child-local caret moves with its physical portal");
    assert_eq!(sessions[0].phase, TextInputPhase::Update);
    assert_eq!(sessions[0].value, before.value);
    assert!((f64::from(sessions[0].caret.x - before.caret.x) - (current.x - initial.x)).abs() < 0.001);
    assert!((f64::from(sessions[0].caret.y - before.caret.y) - (current.y - initial.y)).abs() < 0.001);
}

#[test]
fn a_source_keyboard_click_crosses_the_painted_portal_before_host_capture() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $windowX: number = 0, $windowY: number = 0, $localX: number = 0 }
  events.capture.interaction.pointer.click: [set $windowX = event.position(viewport).x, set $windowY = event.position(viewport).y, set $localX = event.position(@preview).x]

  thing preview
    geometry.position.x: 100
    geometry.position.y: 100
    geometry.size.width: 120
    geometry.size.height: 120
    layout.distribution.padding: 5
    motion.timeline: progress
    motion.timeline.progress.value: 0.5
    motion.animation.from: { geometry.position.x: 20, geometry.position.y: 20 }
    motion.animation.to: { geometry.position.x: 60, geometry.position.y: 60 }
    motion.animation.easing: linear
    structure.package.source: "acme/widget@0.1.0"
    structure.package.system: allow
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  geometry.size.width: 110
  geometry.size.height: 110
  interaction.focus.focusable: true
  interaction.focus.autofocus: true
  state.local: { $h: handle<list<file>>? }
  interaction.pointer.click: set $h = invoke system.file.open()
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let initial = tick(&mut engine, 3.0);
    assert!(initial.diagnostics.is_empty(), "{:#?}", initial.diagnostics);
    let root = root_identity(&engine);
    engine.send(key(20.0, 1, "Space", false));
    tick(&mut engine, 20.0);
    let mut release = key(21.0, 2, "Space", false);
    if let MessageBody::Input(Input { kind: InputKind::Key(key), .. }) = &mut release.body {
        key.kind = desen_frame::KeyPhase::Up;
    }
    engine.send(release);
    let clicked = tick(&mut engine, 21.0);
    assert!(clicked.diagnostics.is_empty(), "{:#?}", clicked.diagnostics);
    assert!(
        clicked.requests.iter().any(|request| matches!(request, Request::FileOpen { .. })),
        "native Space release activates the actual source before host coordinate assertions"
    );
    assert_eq!(
        engine.state(&root, "windowX"),
        Some(Value::Number(100.0)),
        "painted origin40 plus content5 plus the actual child's center55"
    );
    assert_eq!(engine.state(&root, "windowY"), Some(Value::Number(100.0)));
    assert_eq!(engine.state(&root, "localX"), Some(Value::Number(60.0)));
}

fn native_frame_ids(layer: &desen_frame::Layer) -> std::collections::BTreeSet<u64> {
    let mut ids = std::collections::BTreeSet::new();
    let mut todo = vec![layer];
    while let Some(layer) = todo.pop() {
        ids.insert(layer.id);
        if let Some(mask) = &layer.mask {
            todo.push(mask);
        }
        for part in &layer.parts {
            ids.insert(part.id);
            match &part.kind {
                desen_frame::PartKind::Layer(layer) => todo.push(layer),
                desen_frame::PartKind::Text(text) => ids.extend(text.glyphs.iter().map(|glyph| glyph.glyph)),
                desen_frame::PartKind::Image(image) => {
                    ids.insert(image.image);
                }
                _ => {}
            }
        }
    }
    ids
}

#[test]
fn actual_host_and_source_frames_allocate_distinct_native_ids_in_one_window() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  appearance.fill.color: #FFFFFF\n  layout.flow: vertical\n\n  thing first\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n\n  thing second\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  appearance.fill.color: #FC6E51\n  content.text.value: \"native\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let output = tick(&mut engine, 3.0);
    let host = &output.frame.as_ref().expect("actual host frame").root;
    // Direct parts belong to this actual host layer; imported child layer
    // contents keep their own native ids when the compositor is connected.
    let mut host_ids = std::collections::BTreeSet::from([host.id]);
    host_ids.extend(host.parts.iter().map(|part| part.id));
    let frames: Vec<_> = engine.embedded.frames().map(|(_, frame)| native_frame_ids(&frame.root)).collect();
    assert_eq!(frames.len(), 2, "two actual native source frames must exist");
    assert!(
        frames[0].is_disjoint(&frames[1]),
        "independent source native frame counters cannot alias in the composed window"
    );
    assert!(
        frames.iter().all(|ids| host_ids.is_disjoint(ids)),
        "host layer/part/resource ids share the same allocation authority as its actual source frames"
    );
}

#[test]
fn a_remounted_source_never_reuses_its_retired_native_frame_ids() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $shown: boolean = true }\n  interaction.keyboard.key(\"g\"): toggle $shown\n  interaction.keyboard.key(\"h\"): toggle $shown\n\n  thing preview\n    existence.mounted: $shown\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  appearance.fill.color: #FC6E51\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    let old = engine
        .embedded
        .frames()
        .next()
        .map(|(_, frame)| native_frame_ids(&frame.root))
        .expect("actual first source frame");
    engine.send(key(20.0, 1, "g", false));
    tick(&mut engine, 20.0);
    assert_eq!(engine.embedded.frames().count(), 0, "the actual source was unmounted");
    engine.send(key(21.0, 2, "h", false));
    tick(&mut engine, 21.0);
    let new = engine
        .embedded
        .frames()
        .next()
        .map(|(_, frame)| native_frame_ids(&frame.root))
        .expect("actual remounted source frame");
    assert!(
        old.is_disjoint(&new),
        "the new native engine joins the still-live window counter before its first paint"
    );
}

fn composed_rects(frame: &desen_frame::Frame, color: desen_frame::Rgba8) -> Vec<(u64, crate::layout::Rect)> {
    use crate::layout::{Matrix, Rect};
    let mut out = Vec::new();
    let mut todo = vec![(&frame.root, Matrix::IDENTITY)];
    while let Some((layer, parent)) = todo.pop() {
        let matrix = parent.then_apply(&Matrix(layer.transform.map(f64::from)));
        for part in &layer.parts {
            match &part.kind {
                desen_frame::PartKind::Layer(layer) => todo.push((layer, matrix)),
                desen_frame::PartKind::Rect(rect) if rect.fill == Some(desen_frame::Paint::Solid(color)) => {
                    let b = rect.bounds;
                    let local = Rect::new(b.x.into(), b.y.into(), b.width.into(), b.height.into());
                    out.push((part.id, matrix.apply_rect(&local).expect("finite authored frame geometry")));
                }
                _ => {}
            }
        }
    }
    out
}

fn composed_glyphs(frame: &desen_frame::Frame) -> std::collections::BTreeSet<u64> {
    let mut ids = std::collections::BTreeSet::new();
    let mut todo = vec![&frame.root];
    while let Some(layer) = todo.pop() {
        for part in &layer.parts {
            match &part.kind {
                desen_frame::PartKind::Layer(layer) => todo.push(layer),
                desen_frame::PartKind::Text(text) => ids.extend(text.glyphs.iter().map(|glyph| glyph.glyph)),
                _ => {}
            }
        }
    }
    ids
}

#[test]
fn a_native_source_frame_paints_at_the_actual_padded_host_content_box() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: vertical

  thing spacer
    geometry.size.width: 80
    geometry.size.height: 30

  thing preview
    geometry.size.width: 80
    geometry.size.height: 40
    layout.distribution.padding: 5
    structure.package.source: "acme/widget@0.1.0"
"#;
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 70\n  geometry.size.height: 30\n  appearance.fill.color: #FC6E51\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let output = tick(&mut engine, 3.0);
    let portal = engine
        .pipeline()
        .things()
        .find(|&thing| engine.identity(thing).is_some_and(|id| id.ends_with("/preview")))
        .expect("actual mounted portal");
    let bounds = engine.bounds(portal).expect("actual portal bounds");
    let rects = composed_rects(
        output.frame.as_ref().expect("host frame"),
        desen_frame::Rgba8::new(252, 110, 81, 255),
    );
    assert_eq!(rects.len(), 1, "the host Frame must contain the actual native source paint");
    assert_eq!(rects[0].1, crate::layout::Rect::new(bounds.x + 5.0, bounds.y + 5.0, 70.0, 30.0));
}

#[test]
fn native_source_rect_snapping_uses_the_full_actual_host_transform() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free

  thing preview
    geometry.position.x: 10.25
    geometry.position.y: 20.25
    geometry.size.width: 80
    geometry.size.height: 40
    geometry.transform.origin: 0%
    geometry.transform.scale: 2
    structure.package.source: "acme/widget@0.1.0"
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  geometry.size.width: 80
  geometry.size.height: 40
  layout.flow: free

  thing dot
    geometry.position.x: 10.3
    geometry.position.y: 5.25
    geometry.size.width: 10.5
    geometry.size.height: 8.5
    appearance.fill.color: #FC6E51
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let output = tick(&mut engine, 3.0);
    let rects = composed_rects(
        output.frame.as_ref().expect("host frame"),
        desen_frame::Rgba8::new(252, 110, 81, 255),
    );
    assert_eq!(rects.len(), 1, "the transformed native source part must reach the host frame");
    assert_eq!(
        rects[0].1,
        crate::layout::Rect::new(31.0, 31.0, 21.0, 17.0),
        "snap after the real accumulated window transform; child-local rounding loses fractional host placement"
    );
}

#[test]
fn native_source_glyphs_survive_an_empty_resource_delta_and_hide_show() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $shown: boolean = true, $shade: number = 0 }
  interaction.keyboard.key("m"): set $shade = 1
  interaction.keyboard.key("h"): set $shown = false
  interaction.keyboard.key("g"): set $shown = true

  thing preview
    existence.visible: $shown
    geometry.size.width: 120
    geometry.size.height: 40
    structure.package.source: "acme/widget@0.1.0"
    structure.package.parameters: { shade: $shade }
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  structure.parameters: { $shade: number = 0 }
  geometry.size.width: 120
  geometry.size.height: 40
  appearance.fill.color: $shade == 0 ? #FC6E51 : #48CFAD
  content.text.value: "native"
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let first = tick(&mut engine, 3.0).frame.expect("first host frame");
    let glyphs = composed_glyphs(&first);
    assert!(!glyphs.is_empty(), "native source text must be part of the actual host Frame");
    let added: std::collections::BTreeSet<_> =
        first.resources.add.iter().map(desen_frame::Resource::id).collect();
    assert!(glyphs.is_subset(&added), "the renderer receives every first-use source glyph");
    engine.send(key(20.0, 1, "m", false));
    let changed = tick(&mut engine, 20.0).frame.expect("source-only color frame");
    assert_eq!(composed_glyphs(&changed), glyphs, "the native source keeps the same glyph identities");
    assert!(
        changed.resources.add.is_empty(),
        "unchanged glyphs are absent from the later native resource delta"
    );
    assert_eq!(
        composed_rects(&changed, desen_frame::Rgba8::new(72, 207, 173, 255)).len(),
        1,
        "the child produced the later color frame"
    );
    engine.send(key(21.0, 2, "h", false));
    let hidden = tick(&mut engine, 21.0).frame.expect("source hidden frame");
    assert!(composed_glyphs(&hidden).is_empty());
    let removed: std::collections::BTreeSet<_> = hidden.resources.remove.iter().copied().collect();
    assert!(glyphs.is_subset(&removed), "no painted part retains the hidden glyph resources");
    engine.send(key(22.0, 3, "g", false));
    let shown = tick(&mut engine, 22.0).frame.expect("source shown frame");
    assert_eq!(composed_glyphs(&shown), glyphs);
    let restored: std::collections::BTreeSet<_> =
        shown.resources.add.iter().map(desen_frame::Resource::id).collect();
    assert!(
        glyphs.is_subset(&restored),
        "reappearing native glyphs come from the retained live catalogue, including after an empty delta"
    );
    {
        let mut seen = crate::base::hash::WordSet::default();
        let _ = engine.native_frame_heap_bytes(crate::base::bytes::Count::Most, &mut seen);
        let before = desen_counting_allocator::held();
        let aliases: Vec<_> = engine.embedded_frames().map(|(_, frame)| frame.clone()).collect();
        assert!(!aliases.is_empty(), "the actual shown source owns a native snapshot");
        assert_eq!(
            desen_counting_allocator::held() - before,
            (aliases.capacity() * std::mem::size_of::<crate::paint::FrameSnapshot>()) as isize,
            "actual snapshot aliases allocate only their outer Vec, not native layers/resources",
        );
        assert_eq!(
            aliases
                .iter()
                .map(|frame| frame.retained_heap_bytes(crate::base::bytes::Count::Most, &mut seen))
                .sum::<usize>(),
            0,
            "the actual Engine/Instances/Pipeline/store owner walk already counted these shared allocations",
        );
        drop(aliases);
        assert_eq!(
            desen_counting_allocator::held(),
            before,
            "dropping aliases releases precisely their outer buffer"
        );
    }
    crate::paint::check_shared_native_snapshot_allocations()
        .expect("actual shared native snapshot allocation bounds");
    crate::paint::check_native_resource_last_alias().expect("actual COW resource and last-alias lifetime");
    crate::paint::check_native_builder_capture_allocations()
        .expect("actual builder capture/release allocation bounds");
    // This new native cache is a semantics owner, never a frame resource.
    let least = engine
        .embedded_semantics
        .as_ref()
        .expect("actual composed native semantics")
        .heap_bytes(crate::base::bytes::Count::Least);
    let most = engine.embedded_semantics.as_ref().unwrap().heap_bytes(crate::base::bytes::Count::Most);
    assert!(engine.native_source_semantics_heap_bytes(crate::base::bytes::Count::Most) >= most);
    let before = desen_counting_allocator::held();
    drop(engine.embedded_semantics.take());
    let freed =
        usize::try_from(before - desen_counting_allocator::held()).expect("actual semantic cache release");
    assert!(
        freed > 0 && least <= freed && freed <= most,
        "native semantics cache: {least} <= {freed} <= {most}"
    );
}

#[test]
fn a_source_only_paint_change_keeps_its_native_id_and_local_damage() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  appearance.fill.color: #FFFFFF
  layout.flow: free
  state.local: { $green: boolean = false }
  interaction.keyboard.key("g"): set $green = true

  thing preview
    geometry.position.x: 40
    geometry.position.y: 30
    geometry.size.width: 80
    geometry.size.height: 40
    structure.package.source: "acme/widget@0.1.0"
    structure.package.parameters: { green: $green }
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  structure.parameters: { $green: boolean = false }
  geometry.size.width: 80
  geometry.size.height: 40
  layout.flow: free

  thing dot
    geometry.position.x: 5
    geometry.position.y: 7
    geometry.size.width: 10
    geometry.size.height: 10
    appearance.fill.color: $green ? #48CFAD : #FC6E51
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let first = tick(&mut engine, 3.0).frame.expect("first host frame");
    let old = composed_rects(&first, desen_frame::Rgba8::new(252, 110, 81, 255));
    assert_eq!(old.len(), 1, "the actual source rect must be painted");
    engine.send(key(20.0, 1, "g", false));
    let frame = tick(&mut engine, 20.0).frame.expect("actual source-only change must repaint the host");
    let new = composed_rects(&frame, desen_frame::Rgba8::new(72, 207, 173, 255));
    assert_eq!(new.len(), 1);
    assert_eq!(new[0], old[0], "native id and geometry remain stable for a color-only change");
    assert_eq!(new[0].1, crate::layout::Rect::new(45.0, 37.0, 10.0, 10.0));
    assert_eq!(
        frame.damage,
        vec![desen_frame::Rect::new(45.0, 37.0, 10.0, 10.0)],
        "normal per-part diff must damage only the changed native part"
    );
}

#[test]
fn native_source_snap_tracks_the_current_physical_frame_without_a_frame_of_lag() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  state.local: { $progress: number = 0 }
  interaction.keyboard.key("m"): set $progress = 0.5
  interaction.keyboard.key("e"): set $progress = 1

  thing preview
    geometry.position.x: 100.25
    geometry.position.y: 100.25
    geometry.size.width: 90
    geometry.size.height: 50
    layout.distribution.padding: 5
    appearance.fill.color: self.interaction.focus.focus-within ? #45A164 : #C94A53
    motion.timeline: progress
    motion.timeline.progress.value: $progress
    motion.animation.from: { geometry.position.x: 20.25, geometry.position.y: 30.25 }
    motion.animation.to: { geometry.position.x: 60.25, geometry.position.y: 70.25 }
    motion.animation.easing: linear
    structure.package.source: "acme/widget@0.1.0"
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  geometry.size.width: 80
  geometry.size.height: 40
  layout.flow: free
  interaction.focus.focusable: true
  interaction.focus.autofocus: true

  thing dot
    geometry.position.x: 10.3
    geometry.position.y: 5.25
    geometry.size.width: 10.5
    geometry.size.height: 8.5
    appearance.fill.color: #FC6E51
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let mut native_id = None;
    let mut previous_settled = None;
    for (time, pressed, progress) in [(3.0, None, 0.0), (5.0, Some("m"), 0.5), (7.0, Some("e"), 1.0)] {
        if let Some(pressed) = pressed {
            engine.send(key(time - 1.0, time as u64, pressed, false));
        }
        let output = tick(&mut engine, time);
        assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        let rects = composed_rects(
            output.frame.as_ref().expect("current native frame"),
            desen_frame::Rgba8::new(252, 110, 81, 255),
        );
        assert_eq!(rects.len(), 1, "the real source paints once");
        assert_eq!(
            composed_rects(output.frame.as_ref().unwrap(), desen_frame::Rgba8::new(69, 161, 100, 255)).len(),
            1,
            "the real child focus projection invalidates prepared host paint in this frame"
        );
        let (id, actual) = rects[0];
        if let Some(previous) = native_id {
            assert_eq!(id, previous, "motion keeps the native source part");
        }
        native_id = Some(id);
        let expected = crate::layout::Rect::new(35.55 + 40.0 * progress, 40.5 + 40.0 * progress, 10.5, 8.5);
        for (actual, expected) in [
            (actual.x, expected.x),
            (actual.y, expected.y),
            (actual.width, expected.width),
            (actual.height, expected.height),
        ] {
            assert!(
                (actual - expected).abs() < 0.00001,
                "current source physical coordinate {actual} != {expected}; running frame motion disables pixel snapping"
            );
        }
        let portal = engine
            .pipeline()
            .things()
            .find(|&thing| engine.identity(thing).is_some_and(|id| id.ends_with("/preview")))
            .expect("actual mounted source");
        let settled = engine.bounds(portal).expect("settled source frame");
        assert_eq!((settled.x, settled.y), (100.25, 100.25));
        if let Some(previous) = previous_settled {
            assert_eq!(settled, previous, "paint does not change settled layout/readouts");
        }
        previous_settled = Some(settled);
    }
}

#[test]
fn native_source_snap_is_disabled_only_for_its_running_transform_chain_and_resumes() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  state.local: { $playing: boolean = true }
  interaction.keyboard.key("s"): set $playing = false

  thing moving
    geometry.position.x: 10.25
    geometry.position.y: 20.25
    geometry.size.width: 80
    geometry.size.height: 40
    geometry.transform.origin: 0%
    motion.animation.duration: 100s
    motion.animation.play: $playing
    motion.animation.from: { geometry.transform.scale: 1 }
    motion.animation.to: { geometry.transform.scale: 1 }
    motion.animation.easing: linear
    structure.package.source: "acme/widget@0.1.0"

  thing still
    geometry.position.x: 120.25
    geometry.position.y: 20.25
    geometry.size.width: 80
    geometry.size.height: 40
    structure.package.source: "acme/widget@0.1.0"
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  geometry.size.width: 80
  geometry.size.height: 40
  layout.flow: free

  thing dot
    geometry.position.x: 10.3
    geometry.position.y: 5.25
    geometry.size.width: 10.5
    geometry.size.height: 8.5
    appearance.fill.color: #FC6E51
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let first = tick(&mut engine, 3.0);
    assert!(first.diagnostics.is_empty(), "{:#?}", first.diagnostics);
    let mut before = composed_rects(
        first.frame.as_ref().expect("native source frame"),
        desen_frame::Rgba8::new(252, 110, 81, 255),
    );
    before.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    assert_eq!(before.len(), 2);
    let moving = before[0].1;
    assert!(
        (moving.x - 20.55).abs() < 0.00001 && (moving.y - 25.5).abs() < 0.00001,
        "an active identity-valued transform still disables source snap: {moving:?}"
    );
    assert_eq!((moving.width, moving.height), (10.5, 8.5));
    assert_eq!(
        before[1].1,
        crate::layout::Rect::new(131.0, 26.0, 10.0, 8.0),
        "an unrelated source keeps normal pixel snapping while a sibling animates"
    );
    engine.send(key(4.0, 1, "s", false));
    let stopped = tick(&mut engine, 5.0);
    assert!(stopped.diagnostics.is_empty(), "{:#?}", stopped.diagnostics);
    let mut after = composed_rects(
        stopped.frame.as_ref().expect("snap resumes in the stopped frame"),
        desen_frame::Rgba8::new(252, 110, 81, 255),
    );
    after.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    assert_eq!(after.len(), 2);
    assert_eq!((after[0].0, after[1].0), (before[0].0, before[1].0), "neither source remounts");
    assert_eq!(
        after[0].1,
        crate::layout::Rect::new(21.0, 26.0, 10.0, 8.0),
        "snap resumes after the actual transform gate stops"
    );
    assert_eq!(after[1], before[1], "the other source's payload is unchanged");
}

fn reload_document(files: &[(&str, &str)]) -> String {
    let quote = |value: &str| {
        crate::syntax::format_value("source", &Value::text(value), true)
            .expect("native source text formatter")
    };
    let fields: Vec<_> =
        files.iter().map(|(path, text)| format!("{}: {}", quote(path), quote(text))).collect();
    format!("parse-package({{ {} }}).document", fields.join(", "))
}

fn reload_host(first: &str, second: &str, controls: &str, options: &str) -> String {
    format!(
        r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: {{ $phase: number = 0, $tag: number = 7 }}
  state.derived: {{ $first = {first}, $second = {second}, $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }}
{controls}

  thing preview
    geometry.size.width: 160
    geometry.size.height: 80
    structure.package.source: $phase == 0 ? $first : $second
    structure.package.parameters: {{ tag: $tag }}
{options}
"#
    )
}

#[test]
fn source_document_reload_keeps_typed_states_navigation_and_current_host_arguments() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let first = r#"page inner

thing inner
  structure.screen: true
  structure.parameters: { $tag: number = 0 }
  geometry.size.width: 160
  geometry.size.height: 80
  state.local: { $count: number = 1, $zero: number = 0, $result: number = 0 }
  accessibility.label: "Reload state control"
  interaction.focus.focusable: true
  interaction.focus.autofocus: true
  interaction.keyboard.key("i"): increment $count
  interaction.keyboard.key("n"): navigate detail { tag: $tag }
  appearance.fill.color: #FC6E51
  content.text.value: "before inner {$count}"

thing detail
  structure.screen: true
  structure.parameters: { $tag: number = 0 }
  geometry.size.width: 160
  geometry.size.height: 80
  navigation.transition: instant
  state.local: { $count: number = 10, $zero: number = 0, $result: number = 0 }
  accessibility.label: "Reload state control"
  interaction.focus.focusable: true
  interaction.focus.autofocus: true
  interaction.keyboard.key("i"): increment $count
  interaction.keyboard.key("b"): navigate back
  appearance.fill.color: #FC6E51
  content.text.value: "before detail {$count}"
"#;
    let second = first.replace("$count: number = 1,", "$count: number = 100,")
        .replace("$count: number = 10,", "$count: number = 200,")
        .replace("  content.text.value: \"before inner {$count}\"", "  lifecycle.mount: if $count == 2 and $tag == 9 then set $result = 1 / $zero\n  content.text.value: \"after inner {$count}\"")
        .replace("  content.text.value: \"before detail {$count}\"", "  lifecycle.mount: if $count == 11 and $tag == 7 then set $result = 1 / $zero\n  content.text.value: \"after detail {$count}\"");
    let second = second
        .replacen("appearance.fill.color: #FC6E51", "appearance.fill.color: #48CFAD", 1)
        .replace("appearance.fill.color: #FC6E51", "appearance.fill.color: #5D9CEC");
    let one = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", first)]);
    let two = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", &second)]);
    let host =
        reload_host(&one, &two, "  interaction.keyboard.key(\"r\"): [set $tag = 9, set $phase = 1]", "");
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    tick(&mut engine, 3.0);
    engine.send(key(4.0, 1, "i", false));
    tick(&mut engine, 4.0);
    engine.send(key(5.0, 2, "n", false));
    tick(&mut engine, 5.0);
    engine.send(key(6.0, 3, "i", false));
    let old_frame = tick(&mut engine, 6.0).frame.expect("actual old detail frame");
    let old_glyphs = composed_glyphs(&old_frame);
    assert!(!old_glyphs.is_empty(), "old source text is real native paint");
    engine.send(key(10.0, 4, "r", false));
    let output = tick(&mut engine, 10.0);
    let frame = output.frame.expect("actual source replacement paints the host");
    assert_eq!(
        composed_rects(&frame, desen_frame::Rgba8::new(93, 156, 236, 255)).len(),
        1,
        "the new detail remains on the restored stack"
    );
    let glyphs = composed_glyphs(&frame);
    assert!(
        !glyphs.is_empty() && glyphs.is_disjoint(&old_glyphs),
        "replacement native resources join the window counter without reusing retired ids"
    );
    let removed: std::collections::BTreeSet<_> = frame.resources.remove.iter().copied().collect();
    assert!(old_glyphs.is_subset(&removed), "the renderer releases the retired source glyphs");
    let added: std::collections::BTreeSet<_> =
        frame.resources.add.iter().map(desen_frame::Resource::id).collect();
    assert!(glyphs.is_subset(&added));
    tick(&mut engine, 11.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(
        found.len(),
        2,
        "both actual mounted states survive; the entry uses host tag9 and detail keeps its navigation argument7: {found:?}"
    );
    assert!(found.iter().all(
        |error| matches!(error, Value::Record(error) if error.get("code") == Some(&Value::text("R7004")))
    ));
    engine.send(key(12.0, 5, "b", false));
    let back = tick(&mut engine, 12.0).frame.expect("back paints the restored entry");
    assert_eq!(
        composed_rects(&back, desen_frame::Rgba8::new(72, 207, 173, 255)).len(),
        1,
        "back returns to the new code's retained entry mount"
    );
}

#[test]
fn source_reload_resets_changed_named_types_and_initializes_new_state_from_current_overrides() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let first = "page inner\n\nthing inner\n  structure.screen: true\n  structure.parameters: { $tag: number = 0 }\n  geometry.size.width: 160\n  geometry.size.height: 80\n  state.local: { $typed: Counter = { count: 7 }, $stable: number = 3, $zero: number = 0, $result: number = 0 }\n  appearance.fill.color: #FC6E51\n";
    let second = "page inner\n\nthing inner\n  structure.screen: true\n  structure.parameters: { $tag: number = 0 }\n  geometry.size.width: 160\n  geometry.size.height: 80\n  state.local: { $typed: Counter = { count: 200, label: \"fresh\" }, $stable: number = 999, $fresh: number = $tag, $mode: number = var(numbers.base), $zero: number = 0, $result: number = 0 }\n  lifecycle.mount: if $typed.count == 200 and $typed.label == \"fresh\" and $stable == 3 and $fresh == 9 and $mode == 20 then set $result = 1 / $zero\n  appearance.fill.color: #48CFAD\n";
    let variables =
        "variables numbers: number\n  mode theme: light | dark\n  base\n    light: 1\n    dark: 20\n";
    let one = reload_document(&[
        ("package.dsn", &source),
        ("pages/inner.dsn", first),
        ("types.dsn", "type Counter\n  count: number\n"),
        ("variables/numbers.dsn", variables),
    ]);
    let two = reload_document(&[
        ("package.dsn", &source),
        ("pages/inner.dsn", second),
        ("types.dsn", "type Counter\n  count: number\n  label: text\n"),
        ("variables/numbers.dsn", variables),
    ]);
    let host = reload_host(
        &one,
        &two,
        "  interaction.keyboard.key(\"r\"): [set $tag = 9, set $phase = 1]",
        "    structure.package.modes: { theme: dark }",
    );
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    tick(&mut engine, 3.0);
    engine.send(key(10.0, 1, "r", false));
    tick(&mut engine, 10.0);
    tick(&mut engine, 11.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(
        found.len(),
        1,
        "actual replacement must preserve the unchanged cell, reset Counter after its declaration changed, and initialize fresh state from host args/modes: {found:?}"
    );
    assert!(matches!(&found[0], Value::Record(error) if error.get("code") == Some(&Value::text("R7004"))));
}

#[test]
fn rejected_source_reload_keeps_the_last_frame_and_retries_a_valid_current_revision() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let first = "page inner\n\nthing inner\n  structure.screen: true\n  structure.parameters: { $tag: number = 0 }\n  geometry.size.width: 160\n  geometry.size.height: 80\n  state.local: { $count: number = 5, $zero: number = 0, $result: number = 0 }\n  appearance.fill.color: #FC6E51\n";
    let second = first.replace("$count: number = 5", "$count: number = 900").replace(
        "  appearance.fill.color: #FC6E51",
        "  lifecycle.mount: if $count == 5 then set $result = 1 / $zero\n  appearance.fill.color: #48CFAD",
    );
    let one = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", first)]);
    let two = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", &second)]);
    let host = reload_host(
        &one,
        &two,
        "  interaction.keyboard.key(\"r\"): set $phase = 1\n  interaction.keyboard.key(\"g\"): set $phase = 2",
        "    structure.package.entry: $phase == 1 ? \"missing\" : \"inner\"",
    );
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    tick(&mut engine, 3.0);
    let old = engine.embedded_frames().next().expect("actual mounted source frame").1.root.clone();
    engine.send(key(10.0, 1, "r", false));
    tick(&mut engine, 10.0);
    tick(&mut engine, 11.0);
    let found = errors(&mut engine, "errors");
    assert!(
        found.iter().any(
            |error| matches!(error, Value::Record(error) if error.get("code") == Some(&Value::text("D3405")))
        ),
        "report the real invalid entry, rather than replacing valid state: {found:?}"
    );
    let retained = engine.embedded_frames().next().expect("last accepted source frame").1.root.clone();
    assert!(std::rc::Rc::ptr_eq(&old, &retained));
    engine.send(key(12.0, 2, "g", false));
    let accepted = tick(&mut engine, 12.0).frame.expect("valid replacement frame");
    assert_eq!(composed_rects(&accepted, desen_frame::Rgba8::new(72, 207, 173, 255)).len(), 1);
    tick(&mut engine, 13.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(
        found.len(),
        1,
        "a valid retry uses the still-retained state from the last accepted source: {found:?}"
    );
    assert!(matches!(&found[0], Value::Record(error) if error.get("code") == Some(&Value::text("R7004"))));
}

fn capability_page(state: &str, behavior: &str) -> String {
    format!(
        "page inner\n\nthing inner\n  structure.screen: true\n  accessibility.label: \"Source\"\n  structure.parameters: {{ $tag: number = 0 }}\n  geometry.size.width: 160\n  geometry.size.height: 80\n  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n  state.local: {{ {state} }}\n{behavior}\n"
    )
}

fn capability_codes(engine: &mut Engine) -> Vec<String> {
    errors(engine, "errors")
        .iter()
        .filter_map(|value| match value {
            Value::Record(record) => match record.get("code") {
                Some(Value::Text(code)) => Some(code.to_string()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn source_reload_keeps_raw_handle_thing_and_document_values_without_reusing_their_owners() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let state = "$h: handle<list<file>>?, $same: handle<list<file>>?, $new: handle<list<file>>?, $bundle: any = { target: self, document: parse-expr(\"1 + 2\").value }, $sameBundle: any = $bundle, $zero: number = 0, $result: number = 0";
    let before = capability_page(
        state,
        "  interaction.keyboard.key(\"s\"): [set $h = invoke system.file.open(), set $same = $h]\n  appearance.fill.color: #FC6E51",
    );
    let after = capability_page(
        &state.replace("parse-expr(\"1 + 2\")", "parse-expr(\"9\")"),
        r#"  lifecycle.mount: if $h != none and $h == $same and $h.status == cancelled and $bundle == $sameBundle and $bundle.target != self and $bundle.target != none and $bundle.document == parse-expr("1 + 2").value then set $result = 1 / $zero
  interaction.keyboard.key("n"): set $new = invoke system.file.open()
  network.response($new): if event.status == cancelled and $h.status == cancelled and $new.id != $h.id then set $result = 1 / $zero
  appearance.fill.color: #48CFAD"#,
    );
    let one = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", &before)]);
    let two = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", &after)]);
    let host = reload_host(
        &one,
        &two,
        "  interaction.keyboard.key(\"r\"): set $phase = 1",
        "    structure.package.system: allow",
    );
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    tick(&mut engine, 3.0);
    engine.send(key(5.0, 1, "s", false));
    let requested = tick(&mut engine, 5.0);
    let old = requested
        .requests
        .iter()
        .find_map(|r| match r {
            desen_frame::Request::FileOpen { id, .. } => Some(*id),
            _ => None,
        })
        .expect("actual old pending source request");
    engine.send(key(10.0, 2, "r", false));
    let replaced = tick(&mut engine, 10.0);
    assert!(
        replaced
            .requests
            .iter()
            .any(|r| matches!(r, desen_frame::Request::RequestCancel { id } if *id == old)),
        "actual old transport is cancelled when other runtime work restarts"
    );
    tick(&mut engine, 11.0);
    assert_eq!(
        capability_codes(&mut engine),
        vec!["R7004"],
        "same raw handle/record/document values survive; old thing cannot alias the new arena, and pending old handle is cancelled"
    );
    engine.send(key(12.0, 3, "n", false));
    let requested = tick(&mut engine, 12.0);
    let new = requested
        .requests
        .iter()
        .find_map(|r| match r {
            desen_frame::Request::FileOpen { id, .. } => Some(*id),
            _ => None,
        })
        .expect("actual new request after replacement");
    assert_ne!(old, new);
    engine.send(Message {
        t: 13.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: old,
            part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::List(Vec::new()) },
        }),
    });
    tick(&mut engine, 13.0);
    tick(&mut engine, 14.0);
    assert!(capability_codes(&mut engine).is_empty(), "late old reply cannot complete a new source handle");
    engine.send(Message {
        t: 15.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: new,
            part: desen_frame::DataPart::Cancelled,
        }),
    });
    tick(&mut engine, 15.0);
    tick(&mut engine, 16.0);
    assert_eq!(
        capability_codes(&mut engine),
        vec!["R7004"],
        "the actual new route works and its child handle id differs from the retained old id"
    );
}

#[test]
fn source_reload_preserves_the_old_source_reference_and_never_retargets_its_graph_slot() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let state = "$saved: any, $same: any, $probe: list<number> = []";
    let before = capability_page(
        state,
        "  data.binding: { $feed = items() }\n  interaction.keyboard.key(\"s\"): [set $saved = $feed, set $same = $saved]\n  appearance.fill.color: #FC6E51",
    );
    let after = capability_page(
        state,
        "  data.binding: { $feed = items() }\n  lifecycle.mount: if $saved != none and $saved == $same and $saved != $feed then set $probe = $saved.value\n  appearance.fill.color: #48CFAD",
    );
    let one = reload_document(&[
        ("package.dsn", &source),
        ("pages/inner.dsn", &before),
        ("contract.dsn", "data items(): list<number>\n"),
    ]);
    let two = reload_document(&[
        ("package.dsn", &source),
        ("pages/inner.dsn", &after),
        ("contract.dsn", "data items(): list<number>\n"),
    ]);
    let host = reload_host(
        &one,
        &two,
        "  interaction.keyboard.key(\"r\"): set $phase = 1",
        "    structure.package.data: { items: [7] }",
    );
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    engine.send(key(5.0, 1, "s", false));
    tick(&mut engine, 5.0);
    engine.send(key(10.0, 2, "r", false));
    let frame = tick(&mut engine, 10.0).frame.expect("real replacement source frame");
    assert_eq!(composed_rects(&frame, desen_frame::Rgba8::new(72, 207, 173, 255)).len(), 1);
    tick(&mut engine, 11.0);
    assert_eq!(
        capability_codes(&mut engine),
        vec!["R7011"],
        "raw old capability is equal to its saved copy, distinct from the new declaration, and detached instead of reading a reused graph node"
    );
}

#[test]
fn removed_and_type_changed_capability_cells_do_not_block_a_source_reload() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let before = capability_page(
        "$changed: handle<list<file>>?, $removed: handle<list<file>>?",
        "  interaction.keyboard.key(\"s\"): [set $changed = invoke system.file.open(), set $removed = $changed]\n  appearance.fill.color: #FC6E51",
    );
    let after = capability_page(
        "$changed: number = 7, $zero: number = 0, $result: number = 0",
        "  lifecycle.mount: if $changed == 7 then set $result = 1 / $zero\n  appearance.fill.color: #48CFAD",
    );
    let one = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", &before)]);
    let two = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", &after)]);
    let host = reload_host(
        &one,
        &two,
        "  interaction.keyboard.key(\"r\"): set $phase = 1",
        "    structure.package.system: allow",
    );
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    tick(&mut engine, 3.0);
    engine.send(key(5.0, 1, "s", false));
    let requested = tick(&mut engine, 5.0);
    let old = requested
        .requests
        .iter()
        .find_map(|r| match r {
            desen_frame::Request::FileOpen { id, .. } => Some(*id),
            _ => None,
        })
        .expect("actual old request in removed/retyped cells");
    engine.send(key(10.0, 2, "r", false));
    let output = tick(&mut engine, 10.0);
    assert!(
        output.requests.iter().any(|r| matches!(r, desen_frame::Request::RequestCancel { id } if *id == old))
    );
    assert_eq!(
        composed_rects(
            output.frame.as_ref().expect("new source paint"),
            desen_frame::Rgba8::new(72, 207, 173, 255)
        )
        .len(),
        1
    );
    tick(&mut engine, 11.0);
    assert_eq!(
        capability_codes(&mut engine),
        vec!["R7004"],
        "a removed reference and a changed declaration type cannot veto an otherwise valid replacement"
    );
}

#[test]
fn source_reload_keeps_a_terminal_handle_and_its_actual_immutable_file_reference() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let state = "$h: handle<list<file>>?, $same: handle<list<file>>?, $file: file?, $zero: number = 0, $result: number = 0";
    let before = capability_page(
        state,
        "  interaction.keyboard.key(\"s\"): [set $h = invoke system.file.open(), set $same = $h]\n  network.response($h): if event.status == success then set $file = $h.result[0]\n  appearance.fill.color: $file != none ? #FC6E51 : #CCD1D9",
    );
    let after = capability_page(
        state,
        "  lifecycle.mount: if $h != none and $h == $same and $h.status == success and $h.result[0] == $file and $file.name == \"proof.bin\" and $file.size == 5 then set $result = 1 / $zero\n  appearance.fill.color: #48CFAD",
    );
    let one = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", &before)]);
    let two = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", &after)]);
    let host = reload_host(
        &one,
        &two,
        "  interaction.keyboard.key(\"r\"): set $phase = 1",
        "    structure.package.system: allow",
    );
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    tick(&mut engine, 3.0);
    engine.send(key(5.0, 1, "s", false));
    let requested = tick(&mut engine, 5.0);
    let id = requested
        .requests
        .iter()
        .find_map(|r| match r {
            desen_frame::Request::FileOpen { id, .. } => Some(*id),
            _ => None,
        })
        .expect("real file-open request");
    engine.send(Message {
        t: 6.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: id,
            part: desen_frame::DataPart::End {
                value: desen_frame::ReplyValue::List(vec![desen_frame::ReplyValue::File(
                    desen_frame::File {
                        reference: 711,
                        name: "proof.bin".into(),
                        mime_type: "application/octet-stream".into(),
                        size: 5,
                        bytes: Some(b"proof".to_vec()),
                    },
                )]),
            },
        }),
    });
    let frame = tick(&mut engine, 6.0).frame.expect("real terminal file result paints old source");
    assert_eq!(
        composed_rects(&frame, desen_frame::Rgba8::new(252, 110, 81, 255)).len(),
        1,
        "file response setup completed before the reload"
    );
    engine.send(key(10.0, 2, "r", false));
    tick(&mut engine, 10.0);
    tick(&mut engine, 11.0);
    assert_eq!(
        capability_codes(&mut engine),
        vec!["R7004"],
        "terminal payload is unchanged; file equality still names the actual old grant, not copied bytes or a new file"
    );
}

#[test]
fn a_handle_kept_inside_any_retains_its_original_named_result_type_owner() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let before = capability_page(
        "$h: handle<Counter>?, $held: any, $zero: number = 0, $result: number = 0",
        "  lifecycle.mount: set $h = invoke stamp()\n  network.response($h): if event.status == success then set $held = $h\n  appearance.fill.color: $held != none ? #FC6E51 : #CCD1D9",
    );
    let after = capability_page(
        "$h: handle<Counter>?, $held: any, $bad: handle<Counter>?, $zero: number = 0, $result: number = 0",
        "  lifecycle.create: if $h == none and $held != none and $held.status == success and $held.result.count == 7 then set $result = 1 / $zero\n  lifecycle.mount: set $bad = $held\n  appearance.fill.color: #48CFAD",
    );
    let one = reload_document(&[
        ("package.dsn", &source),
        ("pages/inner.dsn", &before),
        ("contract.dsn", "type Counter\n  count: number\n\naction stamp(): Counter\n"),
        ("samples/stamp.dsn", "sample stamp\n  result: { count: 7 }\n"),
    ]);
    let two = reload_document(&[
        ("package.dsn", &source),
        ("pages/inner.dsn", &after),
        ("contract.dsn", "type Counter\n  count: number\n  label: text\n\naction stamp(): Counter\n"),
        ("samples/stamp.dsn", "sample stamp\n  result: { count: 9, label: \"fresh\" }\n"),
    ]);
    let host = reload_host(&one, &two, "  interaction.keyboard.key(\"r\"): set $phase = 1", "");
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    let mut frame = None;
    for time in [3.0, 4.0, 5.0, 6.0] {
        if let Some(value) = tick(&mut engine, time).frame {
            frame = Some(value);
        }
    }
    assert_eq!(
        composed_rects(
            frame.as_ref().expect("actual completed old action frame"),
            desen_frame::Rgba8::new(252, 110, 81, 255)
        )
        .len(),
        1,
        "native sample setup completed before replacement"
    );
    engine.send(key(10.0, 1, "r", false));
    tick(&mut engine, 10.0);
    tick(&mut engine, 11.0);
    let mut codes = capability_codes(&mut engine);
    codes.sort();
    assert_eq!(
        codes,
        vec!["R7004", "R7006"],
        "any retains the old real handle and result; an equal type name in the new declaration cannot claim its changed definition"
    );
}

#[test]
fn source_reload_preserves_a_stack_whose_configured_entry_was_replaced() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let before = r#"page inner

thing inner
  structure.screen: true
  structure.parameters: { $tag: number = 0 }
  geometry.size.width: 160
  geometry.size.height: 80
  accessibility.label: "Entry"
  interaction.focus.focusable: true
  interaction.focus.autofocus: true
  interaction.keyboard.key("n"): navigate detail { tag: $tag } replace
  appearance.fill.color: #FC6E51

thing detail
  structure.screen: true
  structure.parameters: { $tag: number = 0 }
  geometry.size.width: 160
  geometry.size.height: 80
  accessibility.label: "Detail"
  interaction.focus.focusable: true
  interaction.focus.autofocus: true
  navigation.transition: instant
  state.local: { $count: number = 10, $zero: number = 0, $result: number = 0 }
  interaction.keyboard.key("i"): increment $count
  appearance.fill.color: #FC6E51
"#;
    let after = before.replace("$count: number = 10", "$count: number = 200")
        .replace("  interaction.keyboard.key(\"i\"): increment $count", "  lifecycle.mount: if $count == 11 and $tag == 7 then set $result = 1 / $zero\n  interaction.keyboard.key(\"v\"): if $tag == 7 then set $result = 1 / $zero")
        .replace("appearance.fill.color: #FC6E51", "appearance.fill.color: #5D9CEC");
    let one = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", before)]);
    let two = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", &after)]);
    let host = reload_host(
        &one,
        &two,
        "  interaction.keyboard.key(\"r\"): [set $tag = 9, set $phase = 1]\n  interaction.keyboard.key(\"g\"): set $tag = 100",
        "",
    );
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    tick(&mut engine, 3.0);
    engine.send(key(4.0, 1, "n", false));
    tick(&mut engine, 4.0);
    engine.send(key(5.0, 2, "i", false));
    tick(&mut engine, 5.0);
    engine.send(key(10.0, 3, "r", false));
    let frame = tick(&mut engine, 10.0).frame.expect("actual replacement source frame");
    assert_eq!(
        composed_rects(&frame, desen_frame::Rgba8::new(93, 156, 236, 255)).len(),
        1,
        "the actual detail stack survives although its configured entry was replaced"
    );
    tick(&mut engine, 11.0);
    assert_eq!(
        capability_codes(&mut engine),
        vec!["R7004"],
        "detail keeps its state11 and navigation argument7, rather than new host entry argument9"
    );
    engine.send(key(12.0, 4, "g", false));
    tick(&mut engine, 12.0);
    engine.send(key(13.0, 5, "v", false));
    tick(&mut engine, 13.0);
    tick(&mut engine, 14.0);
    assert_eq!(
        capability_codes(&mut engine),
        vec!["R7004"],
        "later host entry arguments cannot mutate a replacement destination that is not the source entry mount"
    );
}

#[test]
fn source_reload_restores_geometry_delayed_cells_until_initial_layout_settles_then_releases_unmatched_cells()
{
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let before = r#"page inner

thing inner
  structure.screen: true
  structure.parameters: { $tag: number = 0, $defer: boolean = false }
  geometry.size.width: 160
  geometry.size.height: 80

  thing container
    geometry.size.width: 80
    geometry.size.height: 60
    layout.flow: vertical

    thing immediate
      existence.mounted: @container.geometry.space.bounds(viewport).width > 0
      geometry.size: 20
      accessibility.label: "Immediate"
      interaction.focus.focusable: true
      interaction.focus.autofocus: true
      state.local: { $count: number = 1, $zero: number = 0, $result: number = 0 }
      interaction.pointer.press: increment $count
      appearance.fill.color: $count == 2 ? #FC6E51 : #CCD1D9

    thing later
      existence.mounted: not $defer and @container.geometry.space.bounds(viewport).width > 0
      geometry.size: 20
      state.local: { $count: number = 7, $zero: number = 0, $result: number = 0 }
"#;
    let after = before.replace("$count: number = 1,", "$count: number = 100,")
        .replace("$count: number = 7,", "$count: number = 700,")
        .replace("      interaction.pointer.press: increment $count", "      lifecycle.mount: if $count == 2 then set $result = 1 / $zero")
        .replace("      state.local: { $count: number = 700, $zero: number = 0, $result: number = 0 }", "      state.local: { $count: number = 700, $zero: number = 0, $result: number = 0 }\n      lifecycle.mount: if $count == 700 then set $result = 1 / $zero");
    let one = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", before)]);
    let two = reload_document(&[("package.dsn", &source), ("pages/inner.dsn", &after)]);
    let host = reload_host(&one, &two, "  interaction.keyboard.key(\"r\"): set $phase = 1\n  interaction.keyboard.key(\"g\"): set $phase = 2", "")
        .replace("    structure.package.parameters: { tag: $tag }", "    structure.package.parameters: { tag: $tag, defer: $phase == 1 }");
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    tick(&mut engine, 3.0);
    engine.send(pointer(5.0, 1, PointerPhase::Down, 5.0, 5.0));
    let first = tick(&mut engine, 5.0).frame.expect("old geometry-delayed child paint");
    assert_eq!(
        composed_rects(&first, desen_frame::Rgba8::new(252, 110, 81, 255)).len(),
        1,
        "the actual old cell reached2 before replacement"
    );
    engine.send(key(10.0, 2, "r", false));
    tick(&mut engine, 10.0);
    tick(&mut engine, 11.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(found.len(), 1, "layout feedback must restore the cell missing at fresh Launch: {found:?}");
    assert!(
        matches!(&found[0], Value::Record(error) if error.get("code") == Some(&Value::text("R7004")) && matches!(error.get("identity"), Some(Value::Text(id)) if id.ends_with("/container/immediate")))
    );
    engine.send(key(12.0, 3, "g", false));
    tick(&mut engine, 12.0);
    tick(&mut engine, 13.0);
    let found = errors(&mut engine, "errors");
    assert_eq!(
        found.len(),
        1,
        "after real initial stabilization, a later new mount uses its new default700: {found:?}"
    );
    assert!(
        matches!(&found[0], Value::Record(error) if error.get("code") == Some(&Value::text("R7004")) && matches!(error.get("identity"), Some(Value::Text(id)) if id.ends_with("/container/later")))
    );
}

#[test]
fn native_source_semantics_use_actual_host_parent_density_transform_and_clip() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: free\n  accessibility.label: \"Host\"\n\n  thing portal\n    geometry.position.x: 10\n    geometry.position.y: 20\n    geometry.size.width: 80\n    geometry.size.height: 50\n    geometry.transform.origin: 0%\n    geometry.transform.scale: 2\n    layout.distribution.padding: 5\n    accessibility.label: \"Portal\"\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 70\n  geometry.size.height: 40\n  layout.flow: free\n  accessibility.label: \"Source root\"\n\n  thing action\n    geometry.position.x: 60\n    geometry.position.y: 30\n    geometry.size.width: 20\n    geometry.size.height: 20\n    accessibility.role: button\n    accessibility.label: \"Child\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    engine.send(Message {
        t: 2.5,
        body: MessageBody::Environment(desen_frame::EnvironmentUpdate {
            density: Some(2.0),
            ..Default::default()
        }),
    });
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    let diff = out.semantics.expect("one actual composed native semantics diff");
    let portal = diff.add.iter().find(|node| node.name == "Portal").expect("authored host semantics node");
    let root = diff.add.iter().find(|node| node.name == "Source root").expect("actual child semantics root");
    let button = diff.add.iter().find(|node| node.name == "Child").expect("actual native child node");
    assert_eq!(root.parent.as_deref(), Some(portal.id.as_str()));
    assert!(root.id.starts_with(&format!("{}/+", portal.id)));
    assert_eq!(button.parent.as_deref(), Some(root.id.as_str()));
    assert_eq!(
        button.bounds,
        desen_frame::Rect::new(280.0, 180.0, 40.0, 40.0),
        "real host transform and content clip apply to child device bounds exactly once"
    );
    let index = |id: &str| diff.add.iter().position(|node| node.id == id).unwrap();
    assert!(
        index(&portal.id) < index(&root.id) && index(&root.id) < index(&button.id),
        "native add order is parent before child"
    );
    assert!(tick(&mut engine, 4.0).semantics.is_none(), "an unchanged source emits no second diff");
}

#[test]
fn native_source_semantics_preserve_no_node_projection_and_authored_sibling_order() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  accessibility.label: \"Host\"\n\n  thing portal\n    geometry.size.width: 80\n    geometry.size.height: 40\n    structure.package.source: \"acme/widget@0.1.0\"\n\n  thing after\n    geometry.size: 20\n    accessibility.label: \"After\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n\n  thing action\n    geometry.size: 20\n    accessibility.role: button\n    accessibility.label: \"Child\"\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let diff = tick(&mut engine, 3.0).semantics.expect("native composed semantics");
    let host = diff.add.iter().find(|node| node.name == "Host").unwrap();
    let child = diff
        .add
        .iter()
        .find(|node| node.name == "Child")
        .expect("child survives ordinary no-node projection");
    let after = diff.add.iter().find(|node| node.name == "After").unwrap();
    assert_eq!(child.parent.as_deref(), Some(host.id.as_str()));
    assert_eq!(after.parent, child.parent);
    assert_eq!((child.index, after.index), (0, 1));
    assert_eq!(diff.add.len(), 3, "embedding does not manufacture a group, label or editor node");
    assert!(child.id.contains("/portal/+"));
}

#[test]
fn native_source_assist_activates_the_same_child_task_and_window_focus() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $bubbles: number = 0 }\n  interaction.pointer.click: increment $bubbles\n  accessibility.label: \"Host\"\n\n  thing portal\n    geometry.size.width: 80\n    geometry.size.height: 40\n    accessibility.label: \"Portal\"\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n\n  thing action\n    geometry.size: 30\n    state.local: { $count: number = 0, $clicks: number = 0 }\n    accessibility.role: button\n    accessibility.label: \"Child {$count}/{$clicks}\"\n    interaction.focus.focusable: true\n    accessibility.actions.activate: increment $count\n    interaction.pointer.click: increment $clicks\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let diff = tick(&mut engine, 3.0).semantics.expect("native source semantics");
    let id =
        diff.add.iter().find(|node| node.name == "Child 0/0").expect("actual child action node").id.clone();
    engine.send(Message {
        t: 4.0,
        body: MessageBody::Input(desen_frame::Input {
            id: 41,
            kind: desen_frame::InputKind::Assist(desen_frame::AssistInput {
                node: id.clone(),
                action: desen_frame::AssistAction::Activate,
            }),
        }),
    });
    let out = tick(&mut engine, 5.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    let diff = out.semantics.expect("actual child updates after native Assist");
    assert!(
        diff.update.iter().any(|node| node.id == id && node.name == "Child 1/1"),
        "action handler and native click default each run once in the same child"
    );
    assert_eq!(diff.focus, Some(id));
    assert_eq!(
        engine.state(&root_identity(&engine), "bubbles"),
        Some(Value::Number(1.0)),
        "the native click bubbles through the ordinary host boundary once"
    );
}

#[test]
fn native_source_semantics_update_remove_and_retire_the_real_owner() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $show: boolean = true, $label: text = \"first\", $hostClicks: number = 0 }\n  interaction.keyboard.key(\"u\"): set $label = \"second\"\n  interaction.keyboard.key(\"h\"): set $show = false\n  interaction.pointer.click: increment $hostClicks\n  accessibility.label: \"Host\"\n\n  thing portal\n    existence.mounted: $show\n    geometry.size.width: 80\n    geometry.size.height: 40\n    accessibility.label: \"Portal\"\n    structure.package.source: \"acme/widget@0.1.0\"\n    structure.package.parameters: { label: $label }\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  structure.parameters: { $label: text = \"default\" }\n  geometry.size.width: 80\n  geometry.size.height: 40\n  accessibility.label: \"Source root\"\n\n  thing action\n    geometry.size: 20\n    accessibility.role: button\n    accessibility.label: $label\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let first = tick(&mut engine, 3.0).semantics.unwrap();
    let child = first.add.iter().find(|n| n.name == "first").expect("actual source node").id.clone();
    let portal = first.add.iter().find(|n| n.name == "Portal").unwrap().id.clone();
    engine.send(key(4.0, 1, "u", false));
    let update = tick(&mut engine, 5.0).semantics.expect("child-only native update");
    assert!(update.update.iter().any(|n| n.id == child && n.name == "second"));
    assert!(!update.add.iter().any(|n| n.id == child));
    engine.send(key(6.0, 2, "h", false));
    let removed = tick(&mut engine, 7.0).semantics.expect("retirement removes composed nodes");
    assert_eq!(
        removed.remove,
        vec![portal],
        "only the highest removed node is sent; descendants are removed with it"
    );
    engine.send(Message {
        t: 8.0,
        body: MessageBody::Input(desen_frame::Input {
            id: 42,
            kind: desen_frame::InputKind::Assist(desen_frame::AssistInput {
                node: child,
                action: desen_frame::AssistAction::Activate,
            }),
        }),
    });
    tick(&mut engine, 9.0);
    assert_eq!(
        engine.state(&root_identity(&engine), "hostClicks"),
        Some(Value::Number(0.0)),
        "a retired source id never falls into the host action dispatcher"
    );
}

fn semantics_source_document(files: &[(&str, &str)]) -> String {
    let fields = files
        .iter()
        .map(|(path, text)| {
            format!(
                "{}: {}",
                crate::syntax::format_value("source", &Value::text(path), true).unwrap(),
                crate::syntax::format_value("source", &Value::text(text), true).unwrap()
            )
        })
        .collect::<Vec<_>>();
    format!("parse-package({{ {} }}).document", fields.join(", "))
}
#[test]
fn native_source_semantics_replace_generation_without_retaining_old_assist_targets() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let old = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  accessibility.label: \"Source root\"\n\n  thing old\n    geometry.size: 20\n    accessibility.role: button\n    accessibility.label: \"Old action\"\n";
    let new = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 80\n  geometry.size.height: 40\n  accessibility.label: \"Source root\"\n\n  thing current\n    geometry.size: 20\n    state.local: { $count: number = 0 }\n    accessibility.role: button\n    accessibility.label: \"Current {$count}\"\n    accessibility.actions.activate: [increment $count, prevent]\n";
    let first = semantics_source_document(&[("package.dsn", &source), ("pages/inner.dsn", old)]);
    let second = semantics_source_document(&[("package.dsn", &source), ("pages/inner.dsn", new)]);
    let host = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: {{ $new: boolean = false }}\n  state.derived: {{ $first = {first}, $second = {second} }}\n  interaction.keyboard.key(\"r\"): set $new = true\n  accessibility.label: \"Host\"\n\n  thing portal\n    geometry.size.width: 80\n    geometry.size.height: 40\n    accessibility.label: \"Portal\"\n    structure.package.source: $new ? $second : $first\n"
    );
    let mut engine = loaded(&[("package.dsn", &app), ("pages/app.dsn", &host)]);
    let initial = tick(&mut engine, 3.0).semantics.expect("old actual native source semantics");
    let old =
        initial.add.iter().find(|node| node.name == "Old action").expect("old native action").id.clone();
    engine.send(key(4.0, 1, "r", false));
    let changed = tick(&mut engine, 5.0).semantics.expect("native replacement semantics");
    let new = changed
        .add
        .iter()
        .chain(&changed.update)
        .find(|node| node.name == "Current 0")
        .expect("actual new generation node")
        .id
        .clone();
    assert!(changed.remove.contains(&old));
    assert_ne!(new, old);
    assert!(
        old.split("/+").next() == new.split("/+").next(),
        "both generations use the real unchanged host identity"
    );
    engine.send(Message {
        t: 6.0,
        body: MessageBody::Input(desen_frame::Input {
            id: 43,
            kind: desen_frame::InputKind::Assist(desen_frame::AssistInput {
                node: old,
                action: desen_frame::AssistAction::Activate,
            }),
        }),
    });
    assert!(
        tick(&mut engine, 7.0).semantics.is_none(),
        "a removed generation target never becomes an action on the new child"
    );
    engine.send(Message {
        t: 8.0,
        body: MessageBody::Input(desen_frame::Input {
            id: 44,
            kind: desen_frame::InputKind::Assist(desen_frame::AssistInput {
                node: new.clone(),
                action: desen_frame::AssistAction::Activate,
            }),
        }),
    });
    let out = tick(&mut engine, 9.0).semantics.expect("current generation handles Assist");
    assert!(out.update.iter().any(|node| node.id == new && node.name == "Current 1"));
}

fn assist_defaults_child(body: &str) -> Engine {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $keys: number = 0, $actions: number = 0 }\n  interaction.keyboard.key: increment $keys\n  interaction.keyboard.key(none, release): increment $keys\n  accessibility.actions.increment: increment $actions\n  accessibility.actions.decrement: increment $actions\n  accessibility.actions.focus: increment $actions\n\n  thing portal\n    geometry.size.width: 160\n    geometry.size.height: 100\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = format!(
        "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 160\n  geometry.size.height: 100\n{body}"
    );
    loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", &child),
    ])
}

fn send_assist(engine: &mut Engine, t: f64, node: &str, action: desen_frame::AssistAction) {
    engine.send(Message {
        t,
        body: MessageBody::Input(desen_frame::Input {
            id: t as u64,
            kind: desen_frame::InputKind::Assist(desen_frame::AssistInput { node: node.to_string(), action }),
        }),
    });
}

#[test]
fn native_source_assist_focus_resolves_scope_entry_and_reveals_without_refocusing() {
    let mut body = String::from(
        "\n  thing scope\n    geometry.size.width: 160\n    geometry.size.height: 40\n    layout.flow: horizontal\n    accessibility.label: \"Scope\"\n    interaction.focus.focus-scope.entry: last\n\n    thing first\n      geometry.size: 20\n      interaction.focus.focusable: true\n      accessibility.label: \"First\"\n\n    thing last\n      geometry.size: 20\n      interaction.focus.focusable: true\n      accessibility.label: \"Last\"\n\n  thing list\n    geometry.size.width: 160\n    geometry.size.height: 60\n    layout.flow: vertical\n    scroll.scrollable: true\n    scroll.axis: vertical\n",
    );
    for row in 0..32 {
        body.push_str(&format!(
            "\n    thing row{row}\n      geometry.size.width: 160\n      geometry.size.height: 20\n      accessibility.label: \"Row {row}\"\n"
        ));
    }
    let mut engine = assist_defaults_child(&body);
    let first = tick(&mut engine, 3.0).semantics.expect("actual child semantics");
    let id =
        |label: &str| first.add.iter().find(|node| node.name == label).expect("actual child node").id.clone();
    let scope = id("Scope");
    let last = id("Last");
    let far = id("Row 31");
    send_assist(&mut engine, 4.0, &scope, desen_frame::AssistAction::Focus);
    let focused = tick(&mut engine, 5.0);
    assert!(focused.diagnostics.is_empty(), "{:#?}", focused.diagnostics);
    assert_eq!(
        focused.semantics.expect("scope entry focus changes native focus").focus,
        Some(last.clone()),
        "Assist Focus resolves ordinary last entry instead of requiring the scope itself focusable"
    );
    let focus = engine.focused();
    send_assist(&mut engine, 6.0, &far, desen_frame::AssistAction::ScrollIntoView);
    let revealed = tick(&mut engine, 7.0);
    assert!(revealed.diagnostics.is_empty(), "{:#?}", revealed.diagnostics);
    let diff = revealed.semantics.expect("offscreen row moves into the actual portal viewport");
    let row = diff.update.iter().find(|node| node.id == far).expect("revealed real row");
    assert!(
        row.bounds.y >= 0.0 && row.bounds.y + row.bounds.height <= 100.0,
        "native reveal uses the child viewport inside the actual host: {:?}",
        row.bounds
    );
    assert_eq!(diff.focus, Some(last.clone()), "the full semantics diff keeps the unchanged native focus");
    assert_eq!(engine.focused(), focus);
    assert_eq!(engine.state(&root_identity(&engine), "actions"), Some(Value::Number(0.0)));
}

#[test]
fn native_source_assist_focus_resolves_first_descendant_and_keeps_failed_requests() {
    let body = "\n  thing group\n    geometry.size.width: 160\n    geometry.size.height: 40\n    layout.flow: horizontal\n    accessibility.label: \"Group\"\n\n    thing first\n      geometry.size: 20\n      interaction.focus.focusable: true\n      accessibility.label: \"First\"\n\n    thing second\n      geometry.size: 20\n      interaction.focus.focusable: true\n      accessibility.label: \"Second\"\n\n  thing empty\n    geometry.size: 20\n    accessibility.label: \"Empty\"\n";
    let mut engine = assist_defaults_child(body);
    let first = tick(&mut engine, 3.0).semantics.expect("actual child semantics");
    let id =
        |label: &str| first.add.iter().find(|node| node.name == label).expect("actual child node").id.clone();
    let group = id("Group");
    let wanted = id("First");
    let empty = id("Empty");
    send_assist(&mut engine, 4.0, &group, desen_frame::AssistAction::Focus);
    let focused = tick(&mut engine, 5.0);
    assert!(focused.diagnostics.is_empty(), "{:#?}", focused.diagnostics);
    assert_eq!(focused.semantics.expect("ordinary descendant focus").focus, Some(wanted));
    let focus = engine.focused();
    send_assist(&mut engine, 6.0, &empty, desen_frame::AssistAction::Focus);
    let failed = tick(&mut engine, 7.0);
    assert_eq!(engine.focused(), focus, "an empty request cannot clear the existing child focus");
    assert!(failed.semantics.is_none_or(|diff| diff.focus.is_none()));
    assert_eq!(engine.state(&root_identity(&engine), "actions"), Some(Value::Number(0.0)));
}

fn check_assist_orientation(role: &str, flow: &str, orientation: Option<&str>, horizontal: bool) {
    let orientation = orientation
        .map(|orientation| format!("    accessibility.semantics.orientation: {orientation}\n"))
        .unwrap_or_default();
    let body = format!(
        "\n  thing control\n    geometry.size: 40\n    layout.flow: {flow}\n    layout.direction: rtl\n    state.local: {{ $key: text = \"\", $presses: number = 0, $releases: number = 0, $actions: number = 0 }}\n    accessibility.role: {role}\n    accessibility.label: \"{{$key}}:{{$presses}}/{{$releases}}/{{$actions}}\"\n{orientation}    interaction.focus.focusable: true\n    accessibility.actions.increment: increment $actions\n    accessibility.actions.decrement: increment $actions\n    interaction.keyboard.key: [set $key = event.key, increment $presses]\n    interaction.keyboard.key(none, release): increment $releases\n"
    );
    let mut engine = assist_defaults_child(&body);
    let initial = tick(&mut engine, 3.0).semantics.expect("actual child semantics");
    let id = initial.add.iter().find(|node| node.name == ":0/0/0").expect("actual control").id.clone();
    for (step, action, name) in [
        (0, desen_frame::AssistAction::Increment, if horizontal { "ArrowRight" } else { "ArrowUp" }),
        (1, desen_frame::AssistAction::Decrement, if horizontal { "ArrowLeft" } else { "ArrowDown" }),
    ] {
        let t = 4.0 + 2.0 * f64::from(step);
        send_assist(&mut engine, t, &id, action);
        let output = tick(&mut engine, t + 1.0);
        assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        let count = step + 1;
        let expected = format!("{name}:{count}/{count}/{count}");
        assert!(
            output
                .semantics
                .expect("actual synthetic key pair")
                .update
                .iter()
                .any(|node| { node.id == id && node.name == expected }),
            "role={role}, flow={flow}, orientation={orientation:?}: {expected}"
        );
    }
    assert_eq!(
        engine.state(&root_identity(&engine), "keys"),
        Some(Value::Number(4.0)),
        "each key down/up crosses the native HostBoundary once"
    );
    assert_eq!(
        engine.state(&root_identity(&engine), "actions"),
        Some(Value::Number(0.0)),
        "the Assist action itself cannot bubble into the host"
    );
}

#[test]
fn native_source_assist_orientation_uses_native_role_defaults_and_explicit_override() {
    check_assist_orientation("slider", "vertical", None, true);
    check_assist_orientation("separator", "vertical", None, true);
    check_assist_orientation("scrollbar", "horizontal", None, false);
    check_assist_orientation("slider", "horizontal", Some("vertical"), false);
}

#[test]
fn native_source_assist_orientation_uses_effective_horizontal_and_wrap_flow_without_rtl_mirroring() {
    check_assist_orientation("group", "horizontal", None, true);
    check_assist_orientation("group", "wrap", None, true);
    check_assist_orientation("group", "vertical", None, false);
    check_assist_orientation("group", "vertical", Some("horizontal"), true);
}

fn selection_document(mode: &str, extra: &str, children: &str) -> String {
    format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 240\n  geometry.size.height: 100\n  layout.flow: horizontal\n  manipulation.selection.mode: {mode}\n{extra}{children}"
    )
}

fn selection_item(name: &str, extra: &str) -> String {
    format!(
        "\n  thing {name}\n    identity.id: \"{name}\"\n    geometry.size: 40\n    manipulation.selectable: true\n    interaction.focus.focusable: true\n    state.derived: {{ $picked: boolean = self.manipulation.selected }}\n    accessibility.label: \"{name}\"\n    appearance.fill.color: self.manipulation.selected ? #FF0000 : #0000FF\n{extra}"
    )
}

fn selection_engine(source: &str) -> Engine {
    let app = manifest("test/app", Some("app"), "");
    loaded(&[("package.dsn", &app), ("pages/app.dsn", source)])
}

fn selection_input(
    engine: &mut Engine,
    t: f64,
    name: &str,
    kind: desen_frame::PointerPhase,
    pointer_type: desen_frame::PointerType,
    modifiers: desen_frame::Modifiers,
) -> desen_frame::TickOutput {
    let thing = engine.find(&format!("{}/{name}", root_identity(engine))).expect("actual authored item");
    let bounds = engine.bounds(thing).expect("actual settled item geometry");
    engine.send(Message {
        t,
        body: MessageBody::Input(desen_frame::Input {
            id: t as u64,
            kind: desen_frame::InputKind::Pointer(desen_frame::PointerInput {
                kind,
                pointer: 91,
                pointer_type,
                button: Some(desen_frame::PointerButton::Primary),
                buttons: if kind == desen_frame::PointerPhase::Down {
                    vec![desen_frame::PointerButton::Primary]
                } else {
                    Vec::new()
                },
                position: desen_frame::Point {
                    x: (bounds.x + bounds.width / 2.0) as f32,
                    y: (bounds.y + bounds.height / 2.0) as f32,
                },
                pressure: 0.0,
                modifiers,
            }),
        }),
    });
    tick(engine, t + 0.01)
}

fn selection_tap(
    engine: &mut Engine,
    t: f64,
    name: &str,
    kind: desen_frame::PointerType,
    modifiers: desen_frame::Modifiers,
) {
    selection_input(engine, t, name, desen_frame::PointerPhase::Down, kind, modifiers);
    selection_input(engine, t + 1.0, name, desen_frame::PointerPhase::Up, kind, modifiers);
}

fn selection_key_input(
    engine: &mut Engine,
    t: f64,
    name: &str,
    repeat: bool,
    modifiers: desen_frame::Modifiers,
) {
    engine.send(Message {
        t,
        body: MessageBody::Input(desen_frame::Input {
            id: t as u64,
            kind: desen_frame::InputKind::Key(desen_frame::KeyInput {
                kind: desen_frame::KeyPhase::Down,
                key: name.to_string(),
                physical: name.to_string(),
                text: (name.len() == 1).then(|| name.to_string()),
                repeat,
                modifiers,
                clipboard: None,
            }),
        }),
    });
    let output = tick(engine, t + 0.01);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
}

fn selection_values(engine: &mut Engine) -> Value {
    engine.state(&root_identity(engine), "values").expect("actual selection binding")
}

fn selection_texts(ids: &[&str]) -> Value {
    Value::list(ids.iter().map(|id| Value::text(id)).collect())
}

#[test]
fn native_selection_mouse_and_pen_share_single_binding_readout_and_frame() {
    for pointer_type in [desen_frame::PointerType::Mouse, desen_frame::PointerType::Pen] {
        let source = selection_document(
            "single",
            "  state.local: { $value: text?, $required: boolean = false, $enabled: boolean = true }\n  manipulation.selection.value: $value\n  manipulation.selection.required: $required\n  interaction.keyboard.key(\"r\"): set $required = true\n  interaction.keyboard.key(\"d\"): set $enabled = false\n",
            &(selection_item("a", "    existence.enabled: $enabled\n")
                + &selection_item("b", "    interaction.pointer.press: prevent\n")),
        );
        let mut engine = selection_engine(&source);
        tick(&mut engine, 3.0);
        let selected = selection_input(
            &mut engine,
            10.0,
            "a",
            desen_frame::PointerPhase::Down,
            pointer_type,
            Modifiers::default(),
        );
        assert_eq!(
            engine.state(&root_identity(&engine), "value"),
            Some(Value::text("a")),
            "native primary press selects through the real two-way scope binding"
        );
        assert_eq!(
            engine.state(&format!("{}/a", root_identity(&engine)), "picked"),
            Some(Value::Boolean(true))
        );
        let frame = selected.frame.expect("selection changes the actual Frame");
        assert_eq!(composed_rects(&frame, desen_frame::Rgba8::new(255, 0, 0, 255)).len(), 1);
        selection_input(
            &mut engine,
            11.0,
            "a",
            desen_frame::PointerPhase::Up,
            pointer_type,
            Modifiers::default(),
        );
        let toggle = Modifiers { ctrl: true, cmd: true, ..Modifiers::default() };
        selection_tap(&mut engine, 20.0, "a", pointer_type, toggle);
        assert_eq!(engine.state(&root_identity(&engine), "value"), Some(Value::None));
        selection_key_input(&mut engine, 25.0, "r", false, Modifiers::default());
        selection_tap(&mut engine, 30.0, "a", pointer_type, Modifiers::default());
        selection_tap(&mut engine, 40.0, "a", pointer_type, toggle);
        assert_eq!(
            engine.state(&root_identity(&engine), "value"),
            Some(Value::text("a")),
            "required never clears the final selection"
        );
        selection_tap(&mut engine, 50.0, "b", pointer_type, Modifiers::default());
        assert_eq!(
            engine.state(&root_identity(&engine), "value"),
            Some(Value::text("a")),
            "press prevent cancels selection defaults"
        );
        selection_key_input(&mut engine, 60.0, "d", false, Modifiers::default());
        assert_eq!(
            engine.state(&format!("{}/a", root_identity(&engine)), "picked"),
            Some(Value::Boolean(true)),
            "disabled items retain their real selected readout"
        );
    }
}

#[test]
fn native_selection_multiple_keeps_anchor_ranges_and_defers_selected_click() {
    let children = selection_item("a", "")
        + &selection_item("b", "    existence.enabled: false\n")
        + &selection_item("c", "")
        + &selection_item("d", "");
    let source = selection_document(
        "multiple",
        "  state.local: { $values: list<text> = [] }\n  manipulation.selection.values: $values\n  interaction.keyboard.key(\"u\"): set $values = [\"gone\", \"gone\", \"a\"]\n",
        &children,
    );
    let mut engine = selection_engine(&source);
    tick(&mut engine, 3.0);
    let mouse = desen_frame::PointerType::Mouse;
    selection_tap(&mut engine, 10.0, "a", mouse, Modifiers::default());
    assert_eq!(selection_values(&mut engine), selection_texts(&["a"]));
    let toggle = Modifiers { ctrl: true, cmd: true, ..Modifiers::default() };
    selection_tap(&mut engine, 20.0, "c", mouse, toggle);
    assert_eq!(selection_values(&mut engine), selection_texts(&["a", "c"]));
    selection_tap(&mut engine, 30.0, "d", mouse, Modifiers { shift: true, ..Modifiers::default() });
    assert_eq!(
        selection_values(&mut engine),
        selection_texts(&["c", "d"]),
        "shift keeps the real last anchor"
    );
    selection_tap(&mut engine, 40.0, "a", mouse, Modifiers { shift: true, ..toggle });
    assert_eq!(
        selection_values(&mut engine),
        selection_texts(&["c", "d", "a"]),
        "add-range skips disabled b and appends missing ids in mounted tree order"
    );
    selection_input(&mut engine, 50.0, "c", desen_frame::PointerPhase::Down, mouse, Modifiers::default());
    assert_eq!(
        selection_values(&mut engine),
        selection_texts(&["c", "d", "a"]),
        "press on a selected item preserves the group until click"
    );
    selection_input(&mut engine, 51.0, "c", desen_frame::PointerPhase::Up, mouse, Modifiers::default());
    assert_eq!(selection_values(&mut engine), selection_texts(&["c"]));
    selection_key_input(&mut engine, 60.0, "u", false, Modifiers::default());
    assert_eq!(
        selection_values(&mut engine),
        selection_texts(&["gone", "gone", "a"]),
        "authored unknown and duplicate ids are not normalized"
    );
    selection_tap(&mut engine, 70.0, "c", mouse, toggle);
    assert_eq!(selection_values(&mut engine), selection_texts(&["gone", "gone", "a", "c"]));
}

#[test]
fn native_selection_touch_tap_keyboard_navigation_and_typeahead_share_anchor() {
    let children = selection_item("a", "") + &selection_item("b", "") + &selection_item("c", "");
    let source = selection_document(
        "multiple",
        "  state.local: { $values: list<text> = [] }\n  manipulation.selection.values: $values\n  manipulation.selection.follows-focus: true\n  interaction.focus.focus-scope.navigation: horizontal-arrows\n  interaction.focus.focus-scope.typeahead: true\n",
        &children,
    );
    let mut engine = selection_engine(&source);
    tick(&mut engine, 3.0);
    selection_input(
        &mut engine,
        10.0,
        "a",
        desen_frame::PointerPhase::Down,
        desen_frame::PointerType::Touch,
        Modifiers::default(),
    );
    assert_eq!(
        selection_values(&mut engine),
        selection_texts(&[]),
        "touch press cannot select before its unclaimed tap"
    );
    selection_input(
        &mut engine,
        11.0,
        "a",
        desen_frame::PointerPhase::Up,
        desen_frame::PointerType::Touch,
        Modifiers::default(),
    );
    assert_eq!(selection_values(&mut engine), selection_texts(&["a"]));
    selection_key_input(&mut engine, 20.0, "Space", false, Modifiers::default());
    assert_eq!(selection_values(&mut engine), selection_texts(&[]), "Space toggles the same focused item");
    selection_key_input(&mut engine, 21.0, "Space", true, Modifiers::default());
    assert_eq!(selection_values(&mut engine), selection_texts(&[]), "selection ignores repeat");
    selection_key_input(&mut engine, 30.0, "Enter", false, Modifiers::default());
    assert_eq!(selection_values(&mut engine), selection_texts(&["a"]));
    selection_key_input(
        &mut engine,
        40.0,
        "ArrowRight",
        false,
        Modifiers { shift: true, ..Modifiers::default() },
    );
    assert_eq!(selection_values(&mut engine), selection_texts(&["a", "b"]));
    selection_key_input(&mut engine, 50.0, "c", false, Modifiers::default());
    assert_eq!(
        selection_values(&mut engine),
        selection_texts(&["c"]),
        "typeahead's follows-focus effect uses the same scope"
    );
    selection_key_input(
        &mut engine,
        60.0,
        "a",
        false,
        Modifiers { ctrl: true, cmd: true, ..Modifiers::default() },
    );
    assert_eq!(selection_values(&mut engine), selection_texts(&["a", "b", "c"]));
}

#[test]
fn native_selection_assist_uses_child_scope_and_bubbles_pointer_only_once() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $presses: number = 0, $clicks: number = 0, $actions: number = 0 }\n  interaction.pointer.press: increment $presses\n  interaction.pointer.click: increment $clicks\n  accessibility.actions.activate: increment $actions\n\n  thing portal\n    geometry.size.width: 160\n    geometry.size.height: 100\n    structure.package.source: \"acme/widget@0.1.0\"\n";
    let child = "page inner\n\nthing inner\n  structure.screen: true\n  geometry.size.width: 160\n  geometry.size.height: 100\n  state.local: { $values: list<text> = [] }\n  manipulation.selection.mode: multiple\n  manipulation.selection.values: $values\n\n  thing a\n    identity.id: \"a\"\n    geometry.size: 40\n    manipulation.selectable: true\n    interaction.focus.focusable: true\n    state.local: { $presses: number = 0, $clicks: number = 0 }\n    state.derived: { $picked: boolean = self.manipulation.selected, $label: text = $picked ? \"true\" : \"false\" }\n    accessibility.label: \"A {$label}/{$presses}/{$clicks}\"\n    interaction.pointer.press: increment $presses\n    interaction.pointer.click: increment $clicks\n";
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    let first = tick(&mut engine, 3.0).semantics.expect("real child semantics");
    let id =
        first.add.iter().find(|node| node.name == "A false/0/0").expect("actual selectable child").id.clone();
    send_assist(&mut engine, 4.0, &id, desen_frame::AssistAction::Activate);
    let out = tick(&mut engine, 5.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    assert!(
        out.semantics
            .expect("native selected child diff")
            .update
            .iter()
            .any(|node| node.id == id && node.name == "A true/1/1")
    );
    assert_eq!(engine.state(&root_identity(&engine), "presses"), Some(Value::Number(1.0)));
    assert_eq!(engine.state(&root_identity(&engine), "clicks"), Some(Value::Number(1.0)));
    assert_eq!(engine.state(&root_identity(&engine), "actions"), Some(Value::Number(0.0)));
    send_assist(&mut engine, 6.0, &id, desen_frame::AssistAction::Activate);
    let out = tick(&mut engine, 7.0);
    assert!(
        out.semantics
            .expect("same source still owns selection")
            .update
            .iter()
            .any(|node| node.id == id && node.name == "A true/2/2")
    );
    assert_eq!(engine.state(&root_identity(&engine), "clicks"), Some(Value::Number(2.0)));
}

#[test]
fn native_selection_uncontrolled_scope_retires_and_one_way_values_stay_authored() {
    let first = "\n  thing free\n    existence.mounted: $show\n    geometry.size.width: 80\n    geometry.size.height: 40\n    manipulation.selection.mode: single\n\n    thing a\n      identity.id: \"free-a\"\n      geometry.size: 40\n      manipulation.selectable: true\n      state.derived: { $picked: boolean = self.manipulation.selected }\n";
    let one = "\n  thing one\n    geometry.size.width: 120\n    geometry.size.height: 40\n    layout.flow: horizontal\n    manipulation.selection.mode: multiple\n    manipulation.selection.values: [\"ghost\", \"a\", \"a\"]\n    state.derived: { $seen: list<text> = self.manipulation.selection.values }\n\n    thing a\n      identity.id: \"a\"\n      geometry.size: 40\n      manipulation.selectable: true\n      state.derived: { $picked: boolean = self.manipulation.selected }\n\n    thing b\n      identity.id: \"b\"\n      geometry.size: 40\n      manipulation.selectable: true\n";
    let source = selection_document(
        "single",
        "  state.local: { $show: boolean = true }\n  interaction.keyboard.key(\"h\"): set $show = false\n  interaction.keyboard.key(\"s\"): set $show = true\n",
        &(first.to_string() + one),
    );
    let mut engine = selection_engine(&source);
    tick(&mut engine, 3.0);
    selection_tap(&mut engine, 10.0, "free/a", desen_frame::PointerType::Mouse, Modifiers::default());
    let root = root_identity(&engine);
    assert_eq!(engine.state(&format!("{root}/free/a"), "picked"), Some(Value::Boolean(true)));
    assert_eq!(engine.state(&format!("{root}/one/a"), "picked"), Some(Value::Boolean(true)));
    selection_tap(&mut engine, 20.0, "one/b", desen_frame::PointerType::Mouse, Modifiers::default());
    assert_eq!(
        engine.state(&format!("{root}/one"), "seen"),
        Some(selection_texts(&["ghost", "a", "a"])),
        "one-way built-in changes are discarded without normalization"
    );
    selection_key_input(&mut engine, 30.0, "h", false, Modifiers::default());
    assert!(engine.find(&format!("{root}/free/a")).is_none());
    selection_key_input(&mut engine, 40.0, "s", false, Modifiers::default());
    assert_eq!(
        engine.state(&format!("{root}/free/a"), "picked"),
        Some(Value::Boolean(false)),
        "new scope mount does not inherit the retired owner's held selection"
    );
}

fn timer_store_names(output: &TickOutput) -> Vec<&str> {
    output
        .requests
        .iter()
        .filter_map(|request| match request {
            Request::Store { store: Some(store), operation: desen_frame::StoreOperation::Read, .. } => {
                Some(store.as_str())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn embedded_authored_timers_keep_the_forwarded_input_frame_snapshot_and_coalesce_at_the_host_tick() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  accessibility.label: "Timer host"
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $captured = 0, $bubbled = 0 }
  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics }
  events.capture.interaction.keyboard.key: increment $captured
  interaction.keyboard.key: increment $bubbled

  thing preview
    geometry.size.width: 80
    geometry.size.height: 40
    structure.package.source: "acme/widget@0.1.0"
    structure.package.system: allow
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  accessibility.label: "Timed source"
  geometry.size.width: 80
  geometry.size.height: 40
  interaction.focus.focusable: true
  interaction.focus.autofocus: true
  state.local: { $once = 0, $count = 0, $timer: handle<none>? }
  interaction.keyboard.key("a"): [
    after 0ms do [
      increment $once,
      invoke system.store.read(store: $once == 1 and now() == time("1970-01-01T00:00:00.010Z") ? "after-10-once" : "wrong-after"),
    ],
    set $timer = every 20ms do [
      increment $count,
      invoke system.store.read(store: $count == 1 and now() == time("1970-01-01T00:00:00.090Z") ? "every-90-once" : "wrong-every"),
    ],
  ]
  interaction.keyboard.key("b"): invoke system.store.read(store: "forwarded-key-40")
  interaction.keyboard.key("c"): [cancel $timer, invoke system.store.read(store: "cancelled-key-110")]
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    tick(&mut engine, 3.0);
    tick(&mut engine, 4.0);
    assert!(
        errors(&mut engine, "errors").is_empty(),
        "real child timer admission must precede its deeper scheduler assertions"
    );
    let root = root_identity(&engine);
    engine.send(key(10.0, 1, "a", false));
    let created = tick(&mut engine, 11.0);
    assert!(created.diagnostics.is_empty(), "{:#?}", created.diagnostics);
    assert!(created.inputs.iter().any(|input| input.id == 1 && input.consumed));
    assert!(
        timer_store_names(&created).is_empty(),
        "an after0 born in the forwarded input cannot enter that same native frame snapshot"
    );
    assert_eq!(timer_store_names(&tick(&mut engine, 12.0)), ["after-10-once"]);

    // The actual parent frame ends at109; the forwarded input remains at40.
    // The missed every deadlines30/50/70/90 become one native task at90,
    // so this real child input runs before that timer task, not after30.
    engine.send(key(40.0, 2, "b", false));
    let coalesced = tick(&mut engine, 109.0);
    assert_eq!(timer_store_names(&coalesced), ["forwarded-key-40", "every-90-once"]);
    assert!(coalesced.inputs.iter().any(|input| input.id == 2 && input.consumed));
    assert_eq!(engine.state(&root, "captured"), Some(Value::Number(2.0)));
    assert_eq!(engine.state(&root, "bubbled"), Some(Value::Number(2.0)));

    // A message at the next due time110 precedes the captured timer.
    engine.send(key(110.0, 3, "c", false));
    assert_eq!(timer_store_names(&tick(&mut engine, 111.0)), ["cancelled-key-110"]);
    assert!(timer_store_names(&tick(&mut engine, 500.0)).is_empty());
    assert!(errors(&mut engine, "errors").is_empty());
}

#[test]
fn suspended_shell_without_ticks_wakes_embedded_timers_once_at_their_real_due_times() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = ONE.replace(
        "    structure.package.source:",
        "    structure.package.system: allow\n    structure.package.source:",
    );
    let child = r#"page inner

thing inner
  structure.screen: true
  state.local: { $once = 0, $count = 0 }
  lifecycle.mount: [
    after 50ms do [
      increment $once,
      invoke system.store.read(store: $once == 1 and now() == time("1970-01-01T00:00:00.053Z") ? "after-53-once" : "wrong-after"),
    ],
    every 20ms do [
      increment $count,
      invoke system.store.read(store: $count == 1 and now() == time("1970-01-01T00:00:00.203Z") ? "every-203-once" : $count == 2 and now() == time("1970-01-01T00:00:00.223Z") ? "every-223-twice" : "wrong-every"),
    ],
  ]
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", &host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    assert!(timer_store_names(&tick(&mut engine, 3.0)).is_empty());
    tick(&mut engine, 4.0);
    assert!(
        errors(&mut engine, "errors").is_empty(),
        "real child timer admission is the first BASE boundary"
    );
    engine.send(Message {
        t: 20.0,
        body: MessageBody::Environment(EnvironmentUpdate { suspended: Some(true), ..Default::default() }),
    });
    assert!(timer_store_names(&tick(&mut engine, 20.0)).is_empty());

    //07§12.4 permits the shell to omit ticks. No Tick is sent in this gap;
    //this asserts no invented core rule that rejects ticks while suspended.
    assert_eq!(
        engine.send(Message {
            t: 205.0,
            body: MessageBody::Environment(EnvironmentUpdate {
                suspended: Some(false),
                ..Default::default()
            })
        }),
        Reply::None
    );
    let wake = tick(&mut engine, 205.0);
    assert_eq!(timer_store_names(&wake), ["after-53-once", "every-203-once"]);
    assert!(timer_store_names(&tick(&mut engine, 206.0)).is_empty());
    assert_eq!(timer_store_names(&tick(&mut engine, 223.0)), ["every-223-twice"]);
    assert!(errors(&mut engine, "errors").is_empty());
}

#[test]
fn an_opaque_host_file_keeps_its_real_grant_in_source_parameters_and_data_drag_exports() {
    for via_data in [false, true] {
        let app = manifest("test/app", Some("app"), "");
        let source = manifest("acme/widget", Some("inner"), "");
        let binding = if via_data {
            "    structure.package.data: { items: [$file] }"
        } else {
            "    structure.package.parameters: { bundle: { items: [$file] } }"
        };
        let host = format!(
            r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: {{ $open: handle<list<file>>?, $file: file? }}
  interaction.keyboard.key("f"): set $open = invoke system.file.open()
  network.response($open): if event.status == success then set $file = event.result[0]

  thing portal
    existence.mounted: $file != none
    geometry.size.width: 80
    geometry.size.height: 40
    structure.package.source: "acme/widget@0.1.0"
    structure.package.system: allow
{binding}
"#
        );
        let payload = if via_data { "$feed.value[0]" } else { "$bundle.items[0]" };
        let declaration = if via_data {
            "  data.binding: { $feed = items() }"
        } else {
            "  structure.parameters: { $bundle: any }"
        };
        let child = format!(
            r#"page inner

thing inner
  structure.screen: true
  geometry.size.width: 80
  geometry.size.height: 40
  accessibility.label: "Actual file source"
  appearance.fill.color: #0000FF
{declaration}
  manipulation.draggable.effect: copy
  manipulation.draggable.preview: hidden
  manipulation.payload: {payload}
"#
        );
        let mut engine = loaded(&[
            ("package.dsn", &app),
            ("pages/app.dsn", &host),
            ("embedded/acme/widget@0.1.0/package.dsn", &source),
            ("embedded/acme/widget@0.1.0/pages/inner.dsn", &child),
            ("embedded/acme/widget@0.1.0/contract.dsn", "data items(): list<file>\n"),
        ]);
        engine.send(Message {
            t: 2.5,
            body: MessageBody::Environment(desen_frame::EnvironmentUpdate {
                shell: Some(desen_frame::ShellKind::Native),
                ..Default::default()
            }),
        });
        tick(&mut engine, 3.0);
        engine.send(key(4.0, 100, "f", false));
        let request = tick(&mut engine, 4.0)
            .requests
            .into_iter()
            .find_map(|request| match request {
                desen_frame::Request::FileOpen { id, .. } => Some(id),
                _ => None,
            })
            .expect("the host must really request its shell grant");
        engine.send(Message {
            t: 5.0,
            body: MessageBody::Data(desen_frame::DataReply {
                request,
                part: desen_frame::DataPart::End {
                    value: desen_frame::ReplyValue::List(vec![desen_frame::ReplyValue::File(
                        desen_frame::File {
                            reference: 5401,
                            name: "actual-source.bin".into(),
                            mime_type: "application/octet-stream".into(),
                            size: 19,
                            bytes: None,
                        },
                    )]),
                },
            }),
        });
        tick(&mut engine, 5.0);
        tick(&mut engine, 6.0);
        let root = root_identity(&engine);
        let Some(Value::File(original)) = engine.state(&root, "file") else {
            panic!("the actual host result is an immutable File");
        };
        assert_eq!(original.bytes(), None, "the test cannot substitute copied file bytes");
        engine.send(pointer(10.0, 11, PointerPhase::Down, 10.0, 10.0));
        tick(&mut engine, 10.0);
        engine.send(pointer(12.0, 12, PointerPhase::Move, 30.0, 10.0));
        let out = tick(&mut engine, 12.0);
        assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
        let offers: Vec<_> = out
            .requests
            .iter()
            .filter_map(|request| match request {
                desen_frame::Request::DragOffer(offer) => Some(offer),
                _ => None,
            })
            .collect();
        assert_eq!(
            offers.len(),
            1,
            "an actual source File capability must export once, via_data={via_data}: {:?}",
            out.requests
        );
        let offer = offers[0];
        assert_eq!((offer.input, offer.pointer), (11, 1));
        assert_eq!(offer.files.len(), 1);
        let file = &offer.files[0];
        let desen_frame::PartContent::File(grant) = &file.source else {
            panic!("a metadata-only native File must retain its shell grant");
        };
        assert_eq!((grant.reference, grant.size, grant.bytes.as_ref()), (5401, 19, None));
        assert_eq!((&grant.name, &grant.mime_type), (&file.name, &file.mime_type));
        assert_eq!(file.name, original.name());
        assert_eq!(file.mime_type, original.mime_type());
        assert_eq!(file.size, original.size());
        let Some(Value::File(held)) = engine.state(&root, "file") else { panic!("host File remains") };
        assert!(
            crate::value::FileRef::ptr_eq(&original, &held),
            "admission must not mint or replace the actual immutable owner"
        );
    }
}

// Append to engine/tests/library_live.rs: uses its existing loaded/native
// launch/key/tick helpers, not a missing test-only module on BASE.
fn media_owner_fixture(origins: &str, initially_allowed: bool) -> Engine {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = format!(
        r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: {{ $mounted = true, $system = {initially_allowed}, $url = "https://media.example.test/first.mp4" }}
  interaction.keyboard.key("x"): set $mounted = false
  interaction.keyboard.key("r"): set $system = false
  interaction.keyboard.key("c"): set $url = "https://media.example.test/next.mp4"

  thing portal
    existence.mounted: $mounted
    geometry.size.width: 80
    geometry.size.height: 40
    structure.package.source: "acme/widget@0.1.0"
    structure.package.system: $system ? allow : deny
    structure.package.parameters: {{ url: $url }}
"#
    );
    let child = r#"page inner

thing inner
  structure.screen: true
  geometry.size.width: 80
  geometry.size.height: 40
  structure.parameters: { $url: text = "https://media.example.test/first.mp4" }
  content.video.source: $url
  content.video.playing: false
  content.video.time: 0ms
  content.video.muted: true
"#;
    let entries = [
        ("package.dsn", app.as_str()),
        ("pages/app.dsn", host.as_str()),
        ("embedded/acme/widget@0.1.0/package.dsn", source.as_str()),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]
    .into_iter()
    .map(|(path, source)| Entry { path: path.into(), bytes: source.as_bytes().to_vec() })
    .collect();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load {
            archive: Archive::from_entries(entries).unwrap().to_bytes(),
            hash: None,
            bindings: Some(format!(r#"{{"desen":1,"package":"test/app","media":{origins}}}"#).into_bytes()),
        }),
    }) else {
        panic!("load")
    };
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    engine
}
fn media_owner_open(engine: &mut Engine, at: f64) -> u64 {
    let mut opens = Vec::new();
    for offset in 0..3 {
        for request in tick(engine, at + f64::from(offset)).requests {
            if let desen_frame::Request::MediaOpen(open) = request {
                opens.push(open.id);
            }
        }
    }
    assert_eq!(
        opens.len(),
        1,
        "one actual embedded media-open must reach the shell, independently of system:allow"
    );
    opens[0]
}
fn media_owner_ready(engine: &mut Engine, id: u64, at: f64) {
    engine.send(Message {
        t: at,
        body: MessageBody::Data(desen_frame::DataReply {
            request: id,
            part: desen_frame::DataPart::Update {
                value: desen_frame::ReplyValue::Record(vec![
                    ("status".into(), desen_frame::ReplyValue::Text("ready".into())),
                    ("duration".into(), desen_frame::ReplyValue::Number(500.0)),
                    ("time".into(), desen_frame::ReplyValue::Number(0.0)),
                    (
                        "natural-size".into(),
                        desen_frame::ReplyValue::Record(vec![
                            ("width".into(), desen_frame::ReplyValue::Number(16.0)),
                            ("height".into(), desen_frame::ReplyValue::Number(16.0)),
                        ]),
                    ),
                ]),
            },
        }),
    });
}

#[test]
fn embedded_media_is_not_a_system_allow_capability_and_replies_keep_actual_resource_id() {
    let mut engine = media_owner_fixture(r#"["https://media.example.test"]"#, false);
    let id = media_owner_open(&mut engine, 3.0);
    media_owner_ready(&mut engine, id, 6.0);
    let mut resources = Vec::new();
    for t in [6.0, 7.0, 8.0] {
        if let Some(frame) = tick(&mut engine, t).frame {
            resources.extend(frame.resources.add);
        }
    }
    assert!(
        resources.iter().any(|resource| matches!(resource,
        desen_frame::Resource::Media(media) if media.id == id && media.width == 16 && media.height == 16)),
        "the real shell reply must reach the child and its globally shared Frame resource"
    );

    let mut denied = media_owner_fixture("[]", false);
    for t in [3.0, 4.0, 5.0] {
        assert!(
            !tick(&mut denied, t).requests.iter().any(|q| matches!(q, desen_frame::Request::MediaOpen(_))),
            "the outer binding media origins must still deny the child URL"
        );
    }
}

#[test]
fn embedded_media_source_replacement_and_unmount_close_the_actual_decoder_generation() {
    let mut engine = media_owner_fixture(r#"["https://media.example.test"]"#, false);
    let old = media_owner_open(&mut engine, 3.0);
    engine.send(key(6.0, 100, "c", false));
    let mut next = None;
    let mut closed_old = false;
    for t in [6.0, 7.0, 8.0] {
        for request in tick(&mut engine, t).requests {
            match request {
                desen_frame::Request::MediaClose { id } => closed_old |= id == old,
                desen_frame::Request::MediaOpen(open) => next = Some(open.id),
                _ => {}
            }
        }
    }
    let next = next.expect("actual new media source opens");
    assert_ne!(next, old);
    assert!(closed_old);
    media_owner_ready(&mut engine, old, 9.0);
    assert!(
        !tick(&mut engine, 9.0)
            .frame
            .iter()
            .flat_map(|f| &f.resources.add)
            .any(|r| matches!(r, desen_frame::Resource::Media(m) if m.id == old)),
        "late old facts cannot re-admit its id"
    );
    engine.send(key(10.0, 101, "x", false));
    let closed = [10.0, 11.0, 12.0]
        .into_iter()
        .flat_map(|t| tick(&mut engine, t).requests)
        .any(|q| matches!(q, desen_frame::Request::MediaClose { id } if id == next));
    assert!(closed, "source owner retirement must emit MediaClose, not only RequestCancel");
}

#[test]
fn revoking_embedded_system_access_does_not_revoke_an_independent_media_route() {
    let mut engine = media_owner_fixture(r#"["https://media.example.test"]"#, true);
    let id = media_owner_open(&mut engine, 3.0);
    engine.send(key(6.0, 100, "r", false));
    for t in [6.0, 7.0, 8.0] {
        assert!(!tick(&mut engine, t).requests.iter().any(|q| matches!(q,
            desen_frame::Request::MediaClose { id: actual } | desen_frame::Request::RequestCancel { id: actual } if *actual == id)));
    }
    media_owner_ready(&mut engine, id, 9.0);
    let admitted = [9.0, 10.0, 11.0]
        .into_iter()
        .filter_map(|t| tick(&mut engine, t).frame)
        .flat_map(|frame| frame.resources.add)
        .any(|r| matches!(r, desen_frame::Resource::Media(m) if m.id == id));
    assert!(admitted, "the original media reply route must survive only a system permission change");
}

#[test]
fn embedded_media_lends_the_actual_opaque_file_grant_without_recreating_its_identity() {
    let app = manifest("test/app", Some("app"), "");
    let source = manifest("acme/widget", Some("inner"), "");
    let host = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $open: handle<list<file>>?, $file: file? }
  interaction.keyboard.key("f"): set $open = invoke system.file.open()
  network.response($open): if event.status == success then set $file = event.result[0]

  thing portal
    existence.mounted: $file != none
    geometry.size.width: 80
    geometry.size.height: 40
    structure.package.source: "acme/widget@0.1.0"
    structure.package.parameters: { clip: $file }
"#;
    let child = r#"page inner

thing inner
  structure.screen: true
  geometry.size.width: 80
  geometry.size.height: 40
  structure.parameters: { $clip: file? }
  content.video.source: $clip
  content.video.muted: true
"#;
    let mut engine = loaded(&[
        ("package.dsn", &app),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", &source),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child),
    ]);
    engine.send(Message {
        t: 2.5,
        body: MessageBody::Environment(desen_frame::EnvironmentUpdate {
            shell: Some(desen_frame::ShellKind::Native),
            ..Default::default()
        }),
    });
    tick(&mut engine, 3.0);
    engine.send(key(4.0, 100, "f", false));
    let request = tick(&mut engine, 4.0)
        .requests
        .into_iter()
        .find_map(|request| match request {
            desen_frame::Request::FileOpen { id, .. } => Some(id),
            _ => None,
        })
        .expect("the host actually requests its file grant");
    let file = desen_frame::File {
        reference: 5401,
        name: "real-grant.bin".into(),
        mime_type: "application/octet-stream".into(),
        size: 90_000_000,
        bytes: None,
    };
    engine.send(Message {
        t: 5.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request,
            part: desen_frame::DataPart::End {
                value: desen_frame::ReplyValue::List(vec![desen_frame::ReplyValue::File(file.clone())]),
            },
        }),
    });
    let mut sources = Vec::new();
    for t in [5.0, 6.0, 7.0] {
        for request in tick(&mut engine, t).requests {
            if let desen_frame::Request::MediaOpen(open) = request {
                sources.push(open.source);
            }
        }
    }
    assert_eq!(
        sources,
        [desen_frame::MediaSource::File(file)],
        "the real borrowed FileRef must retain its opaque grant/metadata; no fake id, zero bytes or parent recreation"
    );
}

// Append after the previous embedded-media test helpers, old-public Engine API.
#[test]
fn embedded_media_terminal_fact_does_not_lose_its_actual_decoder_close() {
    for terminal in [
        desen_frame::DataPart::Error {
            kind: desen_frame::DataErrorKind::Network,
            message: "decoder failed".into(),
        },
        desen_frame::DataPart::End {
            value: desen_frame::ReplyValue::Record(vec![
                ("status".into(), desen_frame::ReplyValue::Text("ended".into())),
                ("duration".into(), desen_frame::ReplyValue::Number(500.0)),
            ]),
        },
    ] {
        let mut engine = media_owner_fixture(r#"["https://media.example.test"]"#, false);
        let id = media_owner_open(&mut engine, 3.0);
        engine.send(Message {
            t: 6.0,
            body: MessageBody::Data(desen_frame::DataReply { request: id, part: terminal }),
        });
        tick(&mut engine, 6.0);
        engine.send(key(7.0, 100, "c", false));
        assert!(
            [7.0, 8.0, 9.0]
                .into_iter()
                .flat_map(|t| tick(&mut engine, t).requests)
                .any(|q| matches!(q, desen_frame::Request::MediaClose { id: closed } if closed == id)),
            "Error/End facts do not terminate native decoder ownership; actual source replacement closes it"
        );
    }
}
