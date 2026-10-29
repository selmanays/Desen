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
