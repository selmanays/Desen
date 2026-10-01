//! Control values are chosen through the public, unchanged draft API.
//! These regressions also run against the stage's base commit.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::{format_package, parse_package, parse_value};
use desen_core::value::Value;

const MANIFEST: &str =
    "desen 1\n\npackage test/control-values\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const CONTRACT: &str = "type OptionalNote = text?\n\ndata rows(query: text): list<number>\naction save(value: number, note: OptionalNote, finish: number?): number\n";

fn editor() -> Editor {
    let files = [
        ("package.dsn".into(), MANIFEST.as_bytes().to_vec()),
        ("contract.dsn".into(), CONTRACT.as_bytes().to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  structure.screen: true\n  state.local: { $flag = true, $second = false, $count = 7, $label = \"old\", $maybe: text?, $choice: text | number = 3, $saving: handle<number>?, $result: number? }\n  data.binding: { $rows = rows(query: \"all\") }\n  state.derived: { $alias = $rows }\n\n  thing target\n\n  thing sibling\n    state.local: { $secret = true }\n".to_vec()),
        ("templates/consumer.dsn".into(), b"thing consumer\n  structure.template: true\n  structure.parameters: { $source: source<list<number>> }\n  state.local: { $flag = true }\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:?}", editor.errors());
    editor
}

fn line(key: &str) -> LineRef {
    LineRef::new(&ThingRef { page: Page::new("home"), path: vec!["home".into(), "target".into()] }, key)
}

fn labels(editor: &Editor, draft: &ValueDraft) -> Vec<String> {
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let labels: Vec<_> = choices.iter().map(|c| c.label.clone()).collect();
    for (i, label) in labels.iter().enumerate() {
        assert!(!labels[i + 1..].contains(label), "{labels:?}");
    }
    labels
}

fn choose(editor: &Editor, draft: &ValueDraft, label: &str) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let pick =
        &choices.iter().find(|c| c.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}")).pick;
    let next = editor.choose_value(draft, pick).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}

fn input(editor: &Editor, draft: &ValueDraft, label: &str, text: &str) -> ValueDraft {
    let before = format_package(editor.document());
    let choices = editor.options(&Query::ValuePart(draft.clone()));
    let Pick::Input(input) =
        &choices.iter().find(|c| c.label == label).unwrap_or_else(|| panic!("{label}: {choices:?}")).pick
    else {
        panic!()
    };
    let next = editor.complete_value_input(draft, input, text).unwrap();
    assert_eq!(format_package(editor.document()), before);
    next
}

fn steps(editor: &Editor, key: &str, labels: &[&str]) -> ValueDraft {
    let mut draft = editor.begin_value(&line(key)).unwrap();
    for label in labels {
        draft = choose(editor, &draft, label)
    }
    draft
}

fn finish(editor: &Editor, draft: &ValueDraft, source: &str) -> Editor {
    assert!(draft.is_complete(), "{draft:?}");
    assert!(labels(editor, draft).is_empty());
    let command = editor.finish_value(draft).unwrap();
    assert_eq!(
        command,
        Command::Set(
            draft.line().clone(),
            desen_core::syntax::normal::normalize_value(&parse_value(&draft.line().key, source).unwrap())
        )
    );
    let after = editor.apply(&command).unwrap();
    assert!(after.errors().is_empty(), "{:?}", after.errors());
    after
}

#[test]
fn control_forms_reach_the_existing_value_question() {
    let editor = editor();
    let choices = editor.options(&Query::SetValue(line("interaction.pointer.click")));
    for form in ["<if>", "<match>", "<tuple match>", "<guard match>", "<invoke>", "<reload>"] {
        assert!(choices.iter().any(|c| c.label == form), "{form}: {choices:?}");
    }
    let draft = editor.begin_value(&line("existence.visible")).unwrap();
    for form in ["<match>", "<tuple match>", "<guard match>"] {
        assert!(labels(&editor, &draft).contains(&form.into()))
    }
    for form in ["<if>", "<invoke>", "<reload>"] {
        assert!(!labels(&editor, &draft).contains(&form.into()))
    }
    let draft = editor.begin_value(&line("structure.screen")).unwrap();
    assert!(!labels(&editor, &draft).contains(&"<match>".into()));
}

#[test]
fn if_keeps_optional_else_and_both_branch_actions_authored() {
    let editor = editor();
    let draft = steps(&editor, "interaction.pointer.click", &["<if>", "$flag", "<toggle>", "$second"]);
    assert_eq!(labels(&editor, &draft), ["else", "finish"]);
    let no_else = choose(&editor, &draft, "finish");
    finish(&editor, &no_else, "if $flag then toggle $second");
    let draft = choose(&editor, &draft, "else");
    let draft = choose(&editor, &draft, "<set>");
    let draft = choose(&editor, &draft, "$label");
    let draft = input(&editor, &draft, "<text>", "off");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "if $flag then toggle $second else set $label = \"off\"");
}

#[test]
fn empty_action_list_and_explicit_empty_match_arm_follow_warning_validity() {
    let editor = editor();
    let draft = steps(&editor, "interaction.pointer.click", &["<list>"]);
    assert!(labels(&editor, &draft).contains(&"finish".into()), "warnings do not invalidate options");
    let draft = choose(&editor, &draft, "finish");
    let after = finish(&editor, &draft, "[]");
    assert!(
        desen_core::check::check_package(after.document()).iter().any(|d| d.code == "D3306" && !d.is_error())
    );
    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &[
            "<match>", "$flag", "add item", "true", "<list>", "finish", "add item", "_", "<toggle>",
            "$second", "finish",
        ],
    );
    let after = finish(&editor, &draft, "match $flag { true: [], _: toggle $second }");
    assert!(!desen_core::check::check_package(after.document()).iter().any(|d| d.code == "D3306"));
}

#[test]
fn subject_match_finishes_only_when_expression_is_exhaustive() {
    let editor = editor();
    let draft = steps(&editor, "existence.visible", &["<match>", "$flag", "add item", "true", "false"]);
    assert!(!labels(&editor, &draft).contains(&"finish".into()));
    assert!(editor.choose_value(&draft, &Pick::Finish).is_err());
    let draft = choose(&editor, &draft, "add item");
    let draft = choose(&editor, &draft, "false");
    let draft = choose(&editor, &draft, "true");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "match $flag { true: false, false: true }");
    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &["<match>", "$flag", "add item", "true", "<toggle>", "$second", "finish"],
    );
    let after = finish(&editor, &draft, "match $flag { true: toggle $second }");
    assert!(
        desen_core::check::check_package(after.document()).iter().any(|d| d.code == "D2305" && !d.is_error())
    );
}

#[test]
fn guard_match_requires_wildcard_and_uses_prior_negative_facts() {
    let editor = editor();
    let draft =
        steps(&editor, "content.text.value", &["<guard match>", "add item", "<==>", "$maybe", "none"]);
    let draft = input(&editor, &draft, "<text>", "empty");
    assert!(!labels(&editor, &draft).contains(&"finish".into()));
    let draft = choose(&editor, &draft, "add item");
    let draft = choose(&editor, &draft, "_");
    assert!(
        labels(&editor, &draft).contains(&"$maybe".into()),
        "the wildcard arm sees the previous test's negative fact"
    );
    let draft = choose(&editor, &draft, "$maybe");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "match { $maybe == none: \"empty\", _: $maybe }");
}

#[test]
fn tuple_and_alternative_patterns_use_real_compatibility_and_coverage() {
    let editor = editor();
    let draft = steps(
        &editor,
        "existence.visible",
        &[
            "<tuple match>",
            "add item",
            "$flag",
            "add item",
            "$second",
            "finish",
            "add item",
            "<alternative patterns>",
            "add item",
            "<tuple pattern>",
            "true",
            "_",
            "add item",
            "<tuple pattern>",
            "false",
            "_",
            "finish",
            "true",
            "finish",
        ],
    );
    finish(&editor, &draft, "match ($flag, $second) { (true, _) | (false, _): true }");
    let draft = steps(&editor, "existence.visible", &["<match>", "$flag", "add item"]);
    assert!(!labels(&editor, &draft).contains(&"text".into()));
    assert!(editor.choose_value(&draft, &Pick::Value(Value::text("incompatible"))).is_err());
}

#[test]
fn type_test_arm_narrows_subject_through_the_existing_checker() {
    let editor = editor();
    let draft = steps(&editor, "content.text.value", &["<match>", "$choice", "add item", "text"]);
    assert!(labels(&editor, &draft).contains(&"$choice".into()));
    let draft = choose(&editor, &draft, "$choice");
    let draft = choose(&editor, &draft, "add item");
    let draft = choose(&editor, &draft, "_");
    let draft = input(&editor, &draft, "<text>", "number");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "match $choice { text: $choice, _: \"number\" }");
}

#[test]
fn named_optional_match_subject_preserves_none_and_exhaustiveness() {
    let files = [
        ("package.dsn".into(), MANIFEST.as_bytes().to_vec()),
        ("types.dsn".into(), b"type MaybeFlag = boolean?\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  structure.screen: true\n  state.local: { $observed: MaybeFlag = true }\n\n  thing target\n    existence.visible: match $observed { none: true, true: false, false: false }\n".to_vec()),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let diagnostics = desen_core::check::check_package(package.as_ref().unwrap());
    assert!(
        !diagnostics.iter().any(|d| d.is_error()),
        "the real checker must resolve an optional type alias: {diagnostics:?}"
    );
    let editor = Editor::new(&package.unwrap());
    let draft = steps(
        &editor,
        "existence.visible",
        &["<match>", "$observed", "add item", "true", "true", "add item", "false", "true"],
    );
    assert!(!labels(&editor, &draft).contains(&"finish".into()), "none is still uncovered");
    let draft = choose(&editor, &draft, "add item");
    assert!(labels(&editor, &draft).contains(&"none".into()));
    let draft = choose(&editor, &draft, "none");
    let draft = choose(&editor, &draft, "false");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "match $observed { true: true, false: true, none: false }");
}

#[test]
fn action_list_items_can_be_built_without_any_writable_state() {
    let files = [
        ("package.dsn".into(), MANIFEST.as_bytes().to_vec()),
        ("contract.dsn".into(), b"action notify(): none\n".to_vec()),
        (
            "pages/home.dsn".into(),
            b"page home\n\nthing home\n  structure.screen: true\n\n  thing target\n".to_vec(),
        ),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &["<list>", "add item", "<invoke>", "notify", "finish", "finish"],
    );
    finish(&editor, &draft, "invoke notify()");
}

#[test]
fn ordered_actions_drop_branch_facts_after_writes() {
    let editor = editor();
    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &["<if>", "<!=>", "$maybe", "none", "<list>", "add item", "<set>", "$maybe"],
    );
    assert!(
        labels(&editor, &draft).contains(&"none".into()),
        "write targets use their declared type even in a narrowed branch"
    );
    let draft = choose(&editor, &draft, "none");
    let draft = choose(&editor, &draft, "add item");
    let draft = choose(&editor, &draft, "<set>");
    let draft = choose(&editor, &draft, "$label");
    assert!(
        !labels(&editor, &draft).contains(&"$maybe".into()),
        "the first write invalidated the branch fact"
    );
    assert!(
        editor
            .choose_value(&draft, &Pick::Value(parse_value("content.text.value", "$maybe").unwrap()))
            .is_err()
    );
    let draft = input(&editor, &draft, "<text>", "cleared");
    let draft = choose(&editor, &draft, "finish");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "if $maybe != none then [set $maybe = none, set $label = \"cleared\"]");
}

#[test]
fn invoke_keeps_named_required_optional_parameters_and_handle_rhs_explicit() {
    let editor = editor();
    let draft = steps(&editor, "interaction.pointer.click", &["<invoke>", "save"]);
    let offered = labels(&editor, &draft);
    assert!(offered.contains(&"note".into()) && offered.contains(&"<parameter finish>".into()));
    assert!(!offered.contains(&"finish".into()));
    let draft = choose(&editor, &draft, "value");
    let draft = choose(&editor, &draft, "$count");
    let bare = choose(&editor, &draft, "finish");
    finish(&editor, &bare, "invoke save(value: $count)");
    let draft = choose(&editor, &draft, "note");
    let draft = input(&editor, &draft, "<text>", "authored");
    let draft = choose(&editor, &draft, "finish");
    finish(&editor, &draft, "invoke save(value: $count, note: \"authored\")");
    let draft = steps(
        &editor,
        "interaction.pointer.click",
        &["<set>", "$saving", "<invoke>", "save", "value", "$count", "finish"],
    );
    finish(&editor, &draft, "set $saving = invoke save(value: $count)");
    let draft = steps(&editor, "interaction.pointer.click", &["<set>", "$saving", "<conditional>", "$flag"]);
    assert!(
        !labels(&editor, &draft).contains(&"<invoke>".into()),
        "invoke is a whole set RHS, not an arbitrary handle expression"
    );
}

#[test]
fn reload_and_invoke_respect_actual_source_and_screen_scope() {
    let editor = editor();
    let draft = steps(&editor, "interaction.pointer.click", &["<reload>"]);
    assert_eq!(labels(&editor, &draft), ["$rows"], "a derived source alias is not data.binding");
    let draft = choose(&editor, &draft, "$rows");
    finish(&editor, &draft, "reload $rows");
    let thing = ThingRef { page: Page::template("consumer"), path: vec!["consumer".into()] };
    let draft = editor.begin_value(&LineRef::new(&thing, "interaction.pointer.click")).unwrap();
    assert!(!labels(&editor, &draft).contains(&"<invoke>".into()));
    assert!(
        !labels(&editor, &draft).contains(&"<reload>".into()),
        "a source parameter does not declare a reload target"
    );
}

#[test]
fn built_invoke_uses_the_real_engine_request_and_response_protocol() {
    use desen_core::base::archive::{Archive, Entry};
    use desen_core::engine::{Engine, Reply};
    use desen_frame::{Launch, Load, Message, MessageBody, Request, Response, ResponsePart};
    let editor = editor();
    let draft = steps(
        &editor,
        "lifecycle.create",
        &["<set>", "$saving", "<invoke>", "save", "value", "$count", "finish"],
    );
    let editor = finish(&editor, &draft, "set $saving = invoke save(value: $count)");
    let editor = editor
        .apply(&Command::Set(
            line("network.response($saving)"),
            parse_value("network.response($saving)", "set $result = $saving.result").unwrap(),
        ))
        .unwrap();
    let archive = Archive::from_entries(
        format_package(editor.document())
            .into_iter()
            .map(|(path, source)| Entry { path, bytes: source.into_bytes() })
            .collect(),
    )
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let bindings = br#"{"desen":1,"package":"test/control-values","api":"https://backend.test","data":{"rows":{"get":"/rows"}},"actions":{"save":{"post":"/save"}}}"#.to_vec();
    let Reply::Load(result) = engine.send(Message {
        t: 0.0,
        body: MessageBody::Load(Load { archive, hash: None, bindings: Some(bindings) }),
    }) else {
        panic!()
    };
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(Message {
        t: 1.0,
        body: MessageBody::Launch(Launch {
            seed: 9,
            environment: test_host::environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let Reply::Tick(out) = engine.send(Message { t: 2.0, body: MessageBody::Tick }) else { panic!() };
    let request = out
        .requests
        .iter()
        .find_map(
            |r| if let Request::Http(r) = r { r.url.ends_with("/save").then_some(r.clone()) } else { None },
        )
        .unwrap();
    assert_eq!(request.method, desen_frame::HttpMethod::Post);
    assert_eq!(request.body, Some(desen_frame::HttpBody::Bytes(br#"{"value":7}"#.to_vec())));
    assert!(engine.state("screens/home.dsn#home", "saving").is_some_and(|value| !value.is_none()));
    for part in [
        ResponsePart::Head { status: 200, headers: Vec::new() },
        ResponsePart::Chunk { bytes: b"42".to_vec() },
        ResponsePart::End,
    ] {
        engine.send(Message { t: 3.0, body: MessageBody::Response(Response { request: request.id, part }) });
    }
    let Reply::Tick(out) = engine.send(Message { t: 4.0, body: MessageBody::Tick }) else { panic!() };
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.state("screens/home.dsn#home", "result"), Some(Value::Number(42.0)));
}
