#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

use super::*;
use crate::base::sha256::{sha256, to_hex};
use crate::base::{base64, json};
use crate::editor::{LineRef, Query};
use crate::value::Record;

const MANIFEST: &str =
    "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const PAGE: &str = "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n\n  // Preserve the designer's note.\n  thing title\n    content.text.value: \"Original\"\n";

#[test]
fn transport_request_parser_rejects_ids_before_json_number_rounding() {
    for id in ["1.0000000000000001", "1e0", "-0", "9007199254740993"] {
        let source = format!(r#"{{"api":1,"id":{id},"method":"inspect"}}"#);
        assert!(parse_request(source.as_bytes()).is_err(), "{source}");
    }
    let source = br#"{"api":1,"id":9007199254740991,"method":"capabilities"}"#;
    let parsed = parse_request(source).unwrap();
    let response = Session::new().handle(&parsed);
    assert_eq!(response.get("id"), parsed.get("id"));
    assert_eq!(response.get("ok"), Some(&Json::Bool(true)));
}

fn request(method: &str, mut fields: Vec<(&str, Json)>) -> Json {
    let mut envelope = vec![("api", Json::Number(1.0)), ("method", text(method)), ("id", text("test"))];
    envelope.append(&mut fields);
    object(envelope)
}

fn call(session: &mut Session, method: &str, fields: Vec<(&str, Json)>) -> Json {
    json::parse(&session.handle_json(&request(method, fields).to_text())).unwrap()
}

fn result(response: &Json) -> &Json {
    assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{}", response.to_text());
    response.get("result").unwrap()
}

fn code(response: &Json) -> &str {
    assert_eq!(response.get("ok"), Some(&Json::Bool(false)), "{}", response.to_text());
    match response.get("error").unwrap().get("code").unwrap() {
        Json::String(code) => code,
        _ => panic!("error code is not a string"),
    }
}

fn open(session: &mut Session, extra: Vec<(&str, Json)>) -> Json {
    let mut files = vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(PAGE))];
    files.extend(extra);
    call(session, "open", vec![("files", object(files))])
}

fn source(snapshot: &Json, file: &str) -> String {
    match snapshot.get("files").unwrap().get(file).unwrap() {
        Json::String(source) => source.clone(),
        _ => panic!("source is not text"),
    }
}

fn set(target: &str, value: Json) -> Json {
    object(vec![("op", text("set")), ("target", text(target)), ("value", value)])
}

fn edit(session: &mut Session, method: &str, commands: Vec<Json>) -> Json {
    let revision = session.revision().unwrap();
    call(session, method, vec![("expected_revision", text(&revision)), ("commands", Json::Array(commands))])
}

#[test]
fn authoring_capabilities_are_derived_from_current_engine_and_editor() {
    let mut session = Session::new();
    let response = call(&mut session, "capabilities", Vec::new());
    assert_eq!(response.get("revision"), Some(&Json::Null));
    assert_eq!(response.get("id"), Some(&text("test")));
    let result = result(&response);
    assert_eq!(result.get("language"), Some(&Json::Number(f64::from(syntax::LANGUAGE))));
    assert_eq!(
        result.get("command_kinds"),
        Some(&Json::Array(editor::CommandKind::ALL.iter().map(|kind| text(kind.label())).collect()))
    );
    assert_eq!(result.get("value_builder"), Some(&text("typed-partial")));
    assert!(!result.to_text().contains("duplicate"));
}

#[test]
fn authoring_snapshot_preserves_notes_binary_and_ignored_files() {
    let mut session = Session::new();
    let bytes = vec![0, 255, 13, 10, 128];
    let asset = object(vec![("base64", text(&base64::encode(&bytes))), ("mime", text("image/png"))]);
    let hidden = object(vec![("base64", text("AP8="))]);
    let opened =
        open(&mut session, vec![("assets/images/mark.png", asset.clone()), (".private/raw", hidden)]);
    let snapshot = result(&opened);
    assert_eq!(snapshot.get("files").unwrap().get("assets/images/mark.png"), Some(&asset));
    assert!(source(snapshot, "pages/home.dsn").contains("// Preserve the designer's note."));
    assert!(snapshot.get("lines").unwrap().get("pages/home.dsn#home/title").is_some());
    let hidden = snapshot.get("files").unwrap().get(".private/raw").unwrap().clone();
    let changed = edit(
        &mut session,
        "apply",
        vec![set("pages/home.dsn#home/title@content.text.value", text("Human edit"))],
    );
    let snapshot = result(&changed);
    assert_eq!(snapshot.get("files").unwrap().get("assets/images/mark.png"), Some(&asset));
    assert_eq!(snapshot.get("files").unwrap().get(".private/raw"), Some(&hidden));
    assert!(source(snapshot, "pages/home.dsn").contains("// Preserve the designer's note."));
}

#[test]
fn authoring_json_and_rust_use_the_same_transaction_and_diagnostics() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let document = session.document().unwrap().clone();
    let command = Value::record(
        [
            ("op".into(), Value::symbol("set")),
            ("target".into(), Value::text("pages/home.dsn#home@geometry.size.width")),
            ("value".into(), Value::Number(480.0)),
        ]
        .into_iter()
        .collect::<Record>(),
    );
    let (rust, _) = editor::run_commands(
        &document,
        &Value::list(vec![command]),
        None,
        Some(&Value::text("pages/home.dsn")),
    )
    .unwrap();
    let Value::Record(rust) = rust else { panic!("not a record") };
    let response = edit(
        &mut session,
        "apply",
        vec![set("pages/home.dsn#home@geometry.size.width", Json::Number(480.0))],
    );
    let snapshot = result(&response);
    assert_eq!(session.document(), rust.get("document"));
    let written = written_value(rust.get("document").unwrap()).unwrap();
    assert_eq!(
        snapshot.get("diagnostics"),
        Some(&wire::diagnostics_json(&crate::check::check_package(&written.package)))
    );
    let canonical = syntax::format_package(&written.package);
    for (path, expected) in canonical {
        assert_eq!(source(snapshot, &path), expected);
    }
}

#[test]
fn authoring_stale_model_cannot_replace_the_designers_change() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let old_revision = session.revision().unwrap();
    let preview = edit(
        &mut session,
        "preview",
        vec![set("pages/home.dsn#home/title@content.text.value", text("Model proposal"))],
    );
    let token = result(&preview).get("proposal").unwrap().clone();
    let human = edit(
        &mut session,
        "apply",
        vec![set("pages/home.dsn#home/title@content.text.value", text("Human decision"))],
    );
    let accepted = result(&human).clone();
    for fields in [
        vec![("proposal", token)],
        vec![(
            "commands",
            Json::Array(vec![set(
                "pages/home.dsn#home/title@content.text.value",
                text("Old model proposal"),
            )]),
        )],
    ] {
        let mut fields = fields;
        fields.push(("expected_revision", text(&old_revision)));
        let refusal = call(&mut session, "apply", fields);
        assert_eq!(code(&refusal), "stale-revision");
    }
    let current = call(&mut session, "inspect", Vec::new());
    assert_eq!(result(&current), &accepted);
    assert!(source(result(&current), "pages/home.dsn").contains("Human decision"));
}

#[test]
fn authoring_preview_applies_the_exact_candidate_and_keeps_only_latest_token() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let revision = session.revision().unwrap();
    let first = edit(
        &mut session,
        "preview",
        vec![set("pages/home.dsn#home@geometry.size.width", Json::Number(400.0))],
    );
    let old_token = result(&first).get("proposal").unwrap().clone();
    let second = edit(
        &mut session,
        "preview",
        vec![set("pages/home.dsn#home@geometry.size.width", Json::Number(600.0))],
    );
    assert_eq!(session.revision().unwrap(), revision);
    let refused =
        call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", old_token)]);
    assert_eq!(code(&refused), "unknown-proposal");
    let candidate = result(&second).get("snapshot").unwrap().clone();
    let token = result(&second).get("proposal").unwrap().clone();
    let accepted =
        call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]);
    assert_eq!(result(&accepted), &candidate);
    assert_ne!(session.revision().unwrap(), revision);
}

#[test]
fn authoring_refused_atomic_transaction_keeps_every_accepted_value() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let before = call(&mut session, "inspect", Vec::new());
    let revision = session.revision();
    let refused = edit(
        &mut session,
        "apply",
        vec![
            set("pages/home.dsn#home/title@content.text.value", text("Must roll back")),
            set("pages/home.dsn#home@geometry.size.width", text("Not a length")),
        ],
    );
    assert_eq!(code(&refused), "command-refused");
    assert_eq!(revision, session.revision());
    assert!(refused.get("error").unwrap().get("diagnostics").is_some());
    assert_eq!(result(&call(&mut session, "inspect", Vec::new())), result(&before));
}

#[test]
fn authoring_source_bridge_uses_the_property_and_type_parsers() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let response = edit(
        &mut session,
        "apply",
        vec![
            set("pages/home.dsn#home@state.local", object(vec![("$desen", text("{ $count = 0 }"))])),
            set(
                "pages/home.dsn#home/title@content.text.value",
                object(vec![("$desen", text("\"{$count}\""))]),
            ),
            object(vec![
                ("op", text("create")),
                ("kind", text("action-member")),
                ("name", text("submit")),
                ("type", object(vec![("$desen", text("text"))])),
            ]),
        ],
    );
    let snapshot = result(&response);
    let page = source(snapshot, "pages/home.dsn");
    assert!(page.contains("state.local: { $count = 0 }"), "{page}");
    assert!(page.contains("content.text.value: \"{$count}\""), "{page}");
    assert!(source(snapshot, "contract.dsn").contains("action submit(): text"));
}

#[test]
fn authoring_options_are_the_current_editors_choices_not_type_candidates() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    result(&edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("pages/home.dsn#home"))])],
    ));
    let query = Query::SetValue(LineRef::from_identity("pages/home.dsn#home@geometry.size.width").unwrap());
    let expected = session
        .current()
        .unwrap()
        .editor()
        .unwrap()
        .options(&query)
        .into_iter()
        .map(|choice| text(&choice.label))
        .collect::<Vec<_>>();
    let response = call(
        &mut session,
        "options",
        vec![(
            "query",
            object(vec![
                ("name", text("set-value")),
                ("target", text("pages/home.dsn#home@geometry.size.width")),
            ]),
        )],
    );
    let Json::Array(choices) = result(&response).get("choices").unwrap() else { panic!("not choices") };
    let actual = choices.iter().map(|choice| choice.get("label").unwrap().clone()).collect::<Vec<_>>();
    assert_eq!(actual, expected);
    let response = call(
        &mut session,
        "value-controls",
        vec![("target", text("pages/home.dsn#home@geometry.size.width"))],
    );
    assert_eq!(result(&response).get("validity"), Some(&text("type-candidates")));
}

#[test]
fn authoring_reopen_and_invalid_inputs_never_drop_current_source() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let before = result(&call(&mut session, "inspect", Vec::new())).clone();
    let revision = session.revision().unwrap();
    let broken = call(
        &mut session,
        "open",
        vec![
            ("expected_revision", text(&revision)),
            (
                "files",
                object(vec![
                    ("package.dsn", text(MANIFEST)),
                    ("pages/home.dsn", text("page home\nthing home\n  content.text.value: (\n")),
                ]),
            ),
        ],
    );
    assert_eq!(code(&broken), "parse-failed");
    assert_eq!(session.revision().unwrap(), revision);
    let malformed = [
        request("apply", vec![("commands", Json::Array(Vec::new()))]),
        request(
            "apply",
            vec![
                ("expected_revision", text(&revision)),
                (
                    "commands",
                    Json::Array(vec![object(vec![("op", text("set")), ("target", Json::Number(42.0))])]),
                ),
            ],
        ),
        request(
            "apply",
            vec![
                ("expected_revision", text(&revision)),
                ("commands", Json::Array(vec![object(vec![("op", text("rename")), ("op", text("delete"))])])),
            ],
        ),
        request(
            "open",
            vec![
                ("expected_revision", text(&revision)),
                ("files", object(vec![("../package.dsn", text(MANIFEST))])),
            ],
        ),
        request(
            "open",
            vec![
                ("expected_revision", text(&revision)),
                ("files", object(vec![("assets/images/x.png", object(vec![("base64", text("Zh=="))]))])),
            ],
        ),
        object(vec![("api", Json::Number(2.0)), ("method", text("inspect"))]),
        object(vec![
            ("api", Json::Number(1.0)),
            ("method", text("inspect")),
            ("id", Json::Array(Vec::new())),
        ]),
        object(vec![("api", Json::Number(1.0)), ("method", text("inspect")), ("method", text("check"))]),
    ];
    for malformed in malformed {
        let response = session.handle(&malformed);
        assert_eq!(response.get("ok"), Some(&Json::Bool(false)), "{}", response.to_text());
        assert_eq!(session.revision().unwrap(), revision);
        assert_eq!(result(&call(&mut session, "inspect", Vec::new())), &before);
    }
}

#[test]
fn authoring_framing_limits_and_invalid_utf8_have_structured_errors() {
    let mut session = Session::new();
    let bytes = vec![b' '; MAX_REQUEST_BYTES + 1];
    let response = json::parse(&session.handle_bytes(&bytes)).unwrap();
    assert_eq!(code(&response), "request-too-large");
    let response = json::parse(&session.handle_bytes(&[0xFF])).unwrap();
    assert_eq!(code(&response), "invalid-json");
    assert_eq!(session.revision(), None);
}

#[test]
fn authoring_check_distinguishes_language_validity_from_compiler_support() {
    let mut session = Session::new();
    let page = "page home\nthing home\n  state.local: { $value = \"a\" }\n  content.text.value: \"{upper($value)}\"\n  structure.screen: true\n";
    let response = call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(page)),
                ("contract.dsn", text("data messages(): list<text>\n")),
            ]),
        )],
    );
    result(&response);
    let response = call(&mut session, "check", Vec::new());
    let result = result(&response);
    assert_eq!(result.get("valid"), Some(&Json::Bool(true)), "{}", result.to_text());
    assert_eq!(result.get("runnable"), Some(&Json::Bool(false)));
    let Json::Array(unsupported) = result.get("unsupported").unwrap() else { panic!("not diagnostics") };
    assert!(unsupported.iter().any(|diagnostic| diagnostic.get("code") == Some(&text("R7403"))));
}

#[test]
fn authoring_record_order_survives_preview_apply_and_inspection_in_both_modes() {
    for atomic in [true, false] {
        let mut session = Session::new();
        let page = PAGE.replace("\"Original\"", "\"{format-json({ beta: 2, alpha: 1 })}\"");
        result(&call(
            &mut session,
            "open",
            vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))]))],
        ));
        let original = session.document().unwrap().clone();
        let revision = session.revision().unwrap();
        let response = call(
            &mut session,
            "preview",
            vec![
                ("expected_revision", text(&revision)),
                ("atomic", Json::Bool(atomic)),
                (
                    "commands",
                    Json::Array(vec![set(
                        "pages/home.dsn#home/title@content.text.value",
                        object(vec![("$desen", text("\"{format-json({ alpha: 1, beta: 2 })}\""))]),
                    )]),
                ),
            ],
        );
        let snapshot = result(&response).get("snapshot").unwrap().clone();
        assert!(source(&snapshot, "pages/home.dsn").contains("{ alpha: 1, beta: 2 }"));
        let token = result(&response).get("proposal").unwrap().clone();
        let applied =
            call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]);
        assert_eq!(result(&applied), &snapshot);
        assert_ne!(session.revision().unwrap(), revision);
        assert_eq!(session.document().unwrap(), &original, "language equality ignores authored map order");
        assert!(!session.document().unwrap().same(&original));
        assert_eq!(result(&call(&mut session, "inspect", Vec::new())), &snapshot);
    }
}

fn parameter_document(session: &mut Session) {
    let page = format!("{PAGE}\n  thing card\n    data: {{ type: blue }}\n    structure.instance: chip\n");
    let template = "thing chip\n  structure.template: true\n  structure.parameters: { $data: any }\n";
    result(&call(
        session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(&page)),
                ("templates/chip.dsn", text(template)),
            ]),
        )],
    ));
}

#[test]
fn authoring_nested_data_type_field_is_a_value_not_a_command_type_node() {
    let mut structured = Session::new();
    let mut parsed = Session::new();
    parameter_document(&mut structured);
    parameter_document(&mut parsed);
    let target = "pages/home.dsn#home/card@data";
    let structured = edit(
        &mut structured,
        "apply",
        vec![set(target, object(vec![("type", object(vec![("$desen", text("red"))]))]))],
    );
    let parsed =
        edit(&mut parsed, "apply", vec![set(target, object(vec![("$desen", text("{ type: red }"))]))]);
    assert_eq!(result(&structured), result(&parsed));
    assert!(source(result(&structured), "pages/home.dsn").contains("data: { type: red }"));
}

#[test]
fn authoring_json_record_keys_are_nfc_and_normalized_duplicates_preserve_preview() {
    let mut session = Session::new();
    parameter_document(&mut session);
    let target = "pages/home.dsn#home/card@data";
    let revision = session.revision().unwrap();
    let preview = edit(&mut session, "preview", vec![set(target, object(vec![("e\u{301}", text("One"))]))]);
    let token = result(&preview).get("proposal").unwrap().clone();
    let candidate = result(&preview).get("snapshot").unwrap().clone();
    assert!(source(&candidate, "pages/home.dsn").contains("é"));
    let refused = edit(
        &mut session,
        "apply",
        vec![set(target, object(vec![("e\u{301}", text("One")), ("é", text("Two"))]))],
    );
    assert_eq!(code(&refused), "invalid-request");
    assert_eq!(session.revision().unwrap(), revision);
    let applied =
        call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]);
    assert_eq!(result(&applied), &candidate);
}

#[test]
fn authoring_literal_completion_uses_the_editors_globally_valid_input() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    result(&edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("pages/home.dsn#home/title"))])],
    ));
    let revision = session.revision().unwrap();
    let response = call(
        &mut session,
        "complete",
        vec![
            ("expected_revision", text(&revision)),
            ("input", text("<text>")),
            ("text", text("A literal {brace} \"quote\"")),
            (
                "query",
                object(vec![
                    ("name", text("set-value")),
                    ("target", text("pages/home.dsn#home/title@content.text.value")),
                ]),
            ),
        ],
    );
    let candidate = result(&response).get("snapshot").unwrap().clone();
    let token = result(&response).get("proposal").unwrap().clone();
    assert_eq!(session.revision().unwrap(), revision);
    let invalid = call(
        &mut session,
        "complete",
        vec![
            ("expected_revision", text(&revision)),
            ("input", text("<number>")),
            ("text", text("2000")),
            (
                "query",
                object(vec![
                    ("name", text("set-value")),
                    ("target", text("pages/home.dsn#home/title@content.text.weight")),
                ]),
            ),
        ],
    );
    assert_eq!(code(&invalid), "command-refused");
    let applied =
        call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]);
    assert_eq!(result(&applied), &candidate);
}

#[test]
fn authoring_context_only_changes_advance_revision_and_invalidate_old_proposals() {
    let mut session = Session::new();
    result(&open(&mut session, vec![("pages/second.dsn", text("page second\n"))]));
    let files = result(&call(&mut session, "inspect", Vec::new())).get("files").unwrap().clone();
    for command in [
        object(vec![("op", text("select")), ("target", text("pages/home.dsn#home/title"))]),
        object(vec![("op", text("open")), ("target", text("pages/second.dsn"))]),
    ] {
        let revision = session.revision().unwrap();
        let preview = edit(
            &mut session,
            "preview",
            vec![set("pages/home.dsn#home@geometry.size.width", Json::Number(440.0))],
        );
        let token = result(&preview).get("proposal").unwrap().clone();
        let changed = edit(&mut session, "apply", vec![command]);
        assert_eq!(result(&changed).get("files"), Some(&files));
        assert_ne!(session.revision().unwrap(), revision);
        let refusal =
            call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]);
        assert_eq!(code(&refusal), "stale-revision");
    }
}

#[test]
fn authoring_guarded_reopen_preserves_preview_on_failure_and_invalidates_it_on_success() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let revision = session.revision().unwrap();
    let preview = edit(
        &mut session,
        "preview",
        vec![set("pages/home.dsn#home@geometry.size.width", Json::Number(440.0))],
    );
    let token = result(&preview).get("proposal").unwrap().clone();
    let files = object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(PAGE))]);
    assert_eq!(code(&call(&mut session, "open", vec![("files", files.clone())])), "invalid-request");
    assert_eq!(
        code(&call(
            &mut session,
            "open",
            vec![("expected_revision", text("stale")), ("files", files.clone())]
        )),
        "stale-revision"
    );
    result(&call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]));
    let revision = session.revision().unwrap();
    let preview = edit(
        &mut session,
        "preview",
        vec![set("pages/home.dsn#home@geometry.size.width", Json::Number(660.0))],
    );
    let token = result(&preview).get("proposal").unwrap().clone();
    result(&call(&mut session, "open", vec![("expected_revision", text(&revision)), ("files", files)]));
    assert_ne!(session.revision().unwrap(), revision);
    let revision = session.revision().unwrap();
    assert_eq!(
        code(&call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)])),
        "unknown-proposal"
    );
}

fn builder_start(session: &mut Session, target: &str) -> Json {
    let revision = session.revision().unwrap();
    result(&call(
        session,
        "builder-start",
        vec![("expected_revision", text(&revision)), ("target", text(target))],
    ))
    .clone()
}

fn builder_answer(session: &mut Session, builder: &Json, label: &str, input: Option<&str>) -> Json {
    let Json::Array(choices) = builder.get("question").unwrap().get("choices").unwrap() else {
        panic!("no choices")
    };
    let choice = choices
        .iter()
        .find(|choice| choice.get("label") == Some(&text(label)))
        .unwrap_or_else(|| panic!("{label} not offered: {choices:#?}"));
    let revision = session.revision().unwrap();
    let mut fields = vec![
        ("expected_revision", text(&revision)),
        ("builder", builder.get("builder").unwrap().clone()),
        ("choice", choice.get("id").unwrap().clone()),
    ];
    if let Some(input) = input {
        fields.push(("text", text(input)));
    }
    result(&call(session, "builder-answer", fields)).clone()
}

#[test]
fn authoring_typed_builder_constructs_conditional_from_shared_questions() {
    let mut session = Session::new();
    let page = PAGE
        .replace("  structure.screen: true", "  state.local: { $enabled = false }\n  structure.screen: true");
    result(&call(
        &mut session,
        "open",
        vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))]))],
    ));
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    assert_eq!(builder.get("question").unwrap().get("expected"), Some(&text("text")));
    let unfinished = call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", builder.get("builder").unwrap().clone())],
    );
    assert_eq!(code(&unfinished), "command-refused");
    let builder = builder_answer(&mut session, &builder, "conditional", None);
    let builder = builder_answer(&mut session, &builder, "$enabled", None);
    let builder = builder_answer(&mut session, &builder, "<text>", Some("Enabled"));
    let builder = builder_answer(&mut session, &builder, "<text>", Some("Disabled"));
    assert_eq!(builder.get("question"), Some(&Json::Null));
    assert!(session.document().unwrap().same(&original));
    let preview = call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", builder.get("builder").unwrap().clone())],
    );
    let token = result(&preview).get("proposal").unwrap().clone();
    let candidate = result(&preview).get("snapshot").unwrap().clone();
    assert!(source(&candidate, "pages/home.dsn").contains("$enabled ? \"Enabled\" : \"Disabled\""));
    let applied =
        call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]);
    assert_eq!(result(&applied), &candidate);
}

#[test]
fn authoring_builder_tokens_bind_answers_to_revision_question_and_latest_start() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let revision = session.revision().unwrap();
    let original = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &original, "conditional", None);
    let invalid = call(
        &mut session,
        "builder-answer",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", original.get("builder").unwrap().clone()),
            ("choice", text("0")),
        ],
    );
    assert_eq!(code(&invalid), "unknown-builder");
    let replaced = builder_start(&mut session, "pages/home.dsn#home@geometry.size.width");
    let invalid = call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", builder.get("builder").unwrap().clone())],
    );
    assert_eq!(code(&invalid), "unknown-builder");
    let selected = edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("pages/home.dsn#home"))])],
    );
    result(&selected);
    let stale = call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", replaced.get("builder").unwrap().clone())],
    );
    assert_eq!(code(&stale), "stale-revision");
    let revision = session.revision().unwrap();
    let invalid = call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", replaced.get("builder").unwrap().clone())],
    );
    assert_eq!(code(&invalid), "unknown-builder");
}

fn reference_fixture_clean(session: &mut Session) {
    let checked = call(session, "check", Vec::new());
    assert_eq!(result(&checked).get("diagnostics"), Some(&Json::Array(Vec::new())), "{checked:#?}");
}

fn builder_references(session: &mut Session, builder: &Json, path: Json) -> Json {
    let revision = session.revision().unwrap();
    result(&call(
        session,
        "builder-references",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("path", path),
        ],
    ))
    .clone()
}

fn reference_path(navigation: &Json, label: &str) -> Json {
    let Json::Array(entries) = navigation.get("entries").unwrap() else { panic!("no references") };
    let entry = entries
        .iter()
        .find(|e| e.get("label") == Some(&text(label)))
        .unwrap_or_else(|| panic!("{label} missing: {navigation:#?}"));
    let Json::Array(mut path) = navigation.get("path").unwrap().clone() else { panic!("no path") };
    path.push(entry.get("id").unwrap().clone());
    Json::Array(path)
}

fn use_reference(session: &mut Session, builder: &Json, path: Json) -> Json {
    let revision = session.revision().unwrap();
    call(
        session,
        "builder-use-reference",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("path", path),
        ],
    )
}

fn walk_reference(session: &mut Session, builder: &Json, labels: &[&str]) -> Json {
    let mut navigation = builder_references(session, builder, Json::Array(Vec::new()));
    for label in labels {
        let path = reference_path(&navigation, label);
        navigation = builder_references(session, builder, path);
    }
    navigation
}

#[test]
fn authoring_reference_navigation_reaches_deep_members_without_source_answers() {
    let mut session = Session::new();
    let page = PAGE.replace(
        "  structure.screen: true",
        "  state.local: { $user: { profile: { title: text } } = { profile: { title: \"Source\" } } }\n  structure.screen: true",
    );
    result(&call(
        &mut session,
        "open",
        vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))]))],
    ));
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let root = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    assert_eq!(root.get("usable"), Some(&Json::Bool(false)));
    let parent = walk_reference(&mut session, &builder, &["$user", "$user.profile"]);
    assert_eq!(parent.get("usable"), Some(&Json::Bool(false)));
    let path = reference_path(&parent, "$user.profile.title");
    let leaf = builder_references(&mut session, &builder, path.clone());
    assert_eq!(leaf.get("usable"), Some(&Json::Bool(true)));
    let completed = result(&use_reference(&mut session, &builder, path)).clone();
    assert_eq!(completed.get("question"), Some(&Json::Null));
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let stale = use_reference(&mut session, &builder, Json::Array(Vec::new()));
    assert_eq!(code(&stale), "unknown-builder");
    let preview = call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", completed.get("builder").unwrap().clone())],
    );
    let token = result(&preview).get("proposal").unwrap().clone();
    assert!(
        source(result(&preview).get("snapshot").unwrap(), "pages/home.dsn")
            .contains("content.text.value: $user.profile.title")
    );
    result(&call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]));
}

#[test]
fn authoring_reference_navigation_uses_the_current_branch_narrowing() {
    let mut session = Session::new();
    let page = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  state.local: { $user: User? }\n\n  thing form\n    structure.instance: card\n    title: \"Original\"\n";
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(page)),
                ("types.dsn", text("type User = { profile: { title: text } }\n")),
                (
                    "templates/card.dsn",
                    text(
                        "thing card\n  structure.template: true\n  structure.parameters: { $title: text }\n",
                    ),
                ),
            ]),
        )],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home/form@title");
    let builder = builder_answer(&mut session, &builder, "conditional", None);
    let builder = builder_answer(&mut session, &builder, "$user", None);
    let leaf = walk_reference(&mut session, &builder, &["$user", "$user.profile", "$user.profile.title"]);
    assert_eq!(leaf.get("usable"), Some(&Json::Bool(true)));
    let builder = result(&use_reference(&mut session, &builder, leaf.get("path").unwrap().clone())).clone();
    let leaf = walk_reference(&mut session, &builder, &["$user", "$user.profile", "$user.profile.title"]);
    assert_eq!(leaf.get("usable"), Some(&Json::Bool(false)));
    assert_eq!(
        code(&use_reference(&mut session, &builder, leaf.get("path").unwrap().clone())),
        "command-refused"
    );
    let builder = builder_answer(&mut session, &builder, "<text>", Some("Fallback"));
    assert_eq!(builder.get("question"), Some(&Json::Null));
}

#[test]
fn authoring_reference_navigation_opens_only_the_requested_shared_type_step() {
    let mut types = "type T0 = { value: text? }\n".to_string();
    for depth in 1..=20 {
        let previous = depth - 1;
        types.push_str(&format!("type T{depth} = {{ left: T{previous}?, right: T{previous}? }}\n"));
    }
    let mut session = Session::new();
    let page = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  state.local: { $node: T20? }\n\n  thing form\n    structure.instance: card\n    payload: 0\n";
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(page)),
                ("types.dsn", text(&types)),
                (
                    "templates/card.dsn",
                    text(
                        "thing card\n  structure.template: true\n  structure.parameters: { $payload: any }\n",
                    ),
                ),
            ]),
        )],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home/form@payload");
    let mut navigation = walk_reference(&mut session, &builder, &["$node"]);
    let mut label = "$node".to_string();
    for _ in 0..20 {
        let Json::Array(entries) = navigation.get("entries").unwrap() else { panic!("no fields") };
        assert_eq!(entries.len(), 2);
        label.push_str(".left");
        let path = reference_path(&navigation, &label);
        navigation = builder_references(&mut session, &builder, path);
    }
    let Json::Array(entries) = navigation.get("entries").unwrap() else { panic!("no fields") };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].get("label"), Some(&text(&format!("{label}.value"))));
}

#[test]
fn authoring_reference_navigation_preserves_bind_writeability_and_path_ids() {
    let mut session = Session::new();
    let page = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  state.local: { $profile: { nested: { name: text } } = { nested: { name: \"Chosen\" } }, $first = \"First\", $second = \"Second\" }\n  state.derived: { $computed = $profile }\n\n  thing input\n    structure.instance: field\n";
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(page)),
                (
                    "templates/field.dsn",
                    text(
                        "thing field\n  structure.template: true\n  structure.parameters: { $value: bind text = \"\" }\n",
                    ),
                ),
            ]),
        )],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home/input@value");
    let readonly =
        walk_reference(&mut session, &builder, &["$computed", "$computed.nested", "$computed.nested.name"]);
    assert_eq!(readonly.get("usable"), Some(&Json::Bool(false)));
    assert_eq!(
        code(&use_reference(&mut session, &builder, readonly.get("path").unwrap().clone())),
        "command-refused"
    );
    let invalid = use_reference(&mut session, &builder, Json::Array(vec![text("$profile.nested.name")]));
    assert_eq!(code(&invalid), "invalid-input");
    let leaf =
        walk_reference(&mut session, &builder, &["$profile", "$profile.nested", "$profile.nested.name"]);
    assert_eq!(leaf.get("usable"), Some(&Json::Bool(true)));
    let completed = result(&use_reference(&mut session, &builder, leaf.get("path").unwrap().clone())).clone();
    assert_eq!(completed.get("question"), Some(&Json::Null));
}

#[test]
fn authoring_reference_navigation_rejects_long_paths_before_reading_entry_ids() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    reference_fixture_clean(&mut session);
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let path = Json::Array(vec![text("not an entry id"); crate::syntax::lexer::MAX_NESTING + 1]);
    let response = call(
        &mut session,
        "builder-references",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("path", path.clone()),
        ],
    );
    assert_eq!(code(&response), "reference-depth");
    assert_eq!(code(&use_reference(&mut session, &builder, path)), "reference-depth");
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let completed = builder_answer(&mut session, &builder, "<text>", Some("Still valid"));
    assert_eq!(completed.get("question"), Some(&Json::Null));
}

#[test]
fn authoring_reference_navigation_reads_self_capabilities_without_own_leaf_cycles() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let navigation = walk_reference(&mut session, &builder, &["self"]);
    let Json::Array(entries) = navigation.get("entries").unwrap() else { panic!("no capabilities") };
    assert!(entries.iter().any(|entry| entry.get("label") == Some(&text("self.identity.name"))));
    assert!(!entries.iter().any(|entry| entry.get("label") == Some(&text("self.content.text.value"))));
    let path = reference_path(&navigation, "self.identity.name");
    let navigation = builder_references(&mut session, &builder, path.clone());
    assert_eq!(navigation.get("usable"), Some(&Json::Bool(true)));
    assert_eq!(result(&use_reference(&mut session, &builder, path)).get("question"), Some(&Json::Null));
}

#[test]
fn authoring_reference_navigation_catalogs_source_handle_and_file_fields() {
    let mut session = Session::new();
    let page = PAGE.replace("  structure.screen: true", "  data.binding: { $feed = items() }\n  state.local: { $pending: handle<number>?, $file: file? }\n  structure.screen: true");
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(&page)),
                ("contract.dsn", text("data items(): list<text>\n")),
            ]),
        )],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let source = walk_reference(&mut session, &builder, &["$feed"]);
    let Json::Array(entries) = source.get("entries").unwrap() else { panic!("no source fields") };
    assert!(entries.iter().any(|entry| entry.get("label") == Some(&text("$feed.status"))), "{source:#?}");
    let value = entries.iter().find(|entry| entry.get("label") == Some(&text("$feed.value"))).unwrap();
    assert_eq!(value.get("type"), Some(&text("list<text>")));
    assert_eq!(value.get("writable"), Some(&text("list<text>")));
    let status = entries.iter().find(|entry| entry.get("label") == Some(&text("$feed.status"))).unwrap();
    assert_eq!(status.get("writable"), Some(&Json::Null));
    let handle = walk_reference(&mut session, &builder, &["$pending"]);
    let Json::Array(entries) = handle.get("entries").unwrap() else { panic!("no handle fields") };
    assert_eq!(entries.len(), 6);
    assert!(entries.iter().all(|entry| entry.get("writable") == Some(&Json::Null)));
    let file = walk_reference(&mut session, &builder, &["$file"]);
    let Json::Array(entries) = file.get("entries").unwrap() else { panic!("no file fields") };
    assert_eq!(entries.len(), 4);
    assert!(entries.iter().all(|entry| entry.get("writable") == Some(&Json::Null)));
}

#[test]
fn authoring_reference_navigation_preserves_named_present_types_and_key_metadata() {
    let mut session = Session::new();
    let page = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  state.local: { $user: Layer }\n\n  thing form\n    structure.instance: card\n    payload: { id: \"Original\", name: \"Original\" }\n";
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(page)),
                (
                    "types.dsn",
                    text(
                        "type User key id\n  id: text\n  name: text\n\ntype Maybe = User?\ntype Layer = Maybe?\n",
                    ),
                ),
                (
                    "templates/card.dsn",
                    text(
                        "thing card\n  structure.template: true\n  structure.parameters: { $payload: User }\n",
                    ),
                ),
            ]),
        )],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home/form@payload");
    let builder = builder_answer(&mut session, &builder, "conditional", None);
    let builder = builder_answer(&mut session, &builder, "$user", None);
    let navigation = walk_reference(&mut session, &builder, &["$user"]);
    assert_eq!(navigation.get("current").unwrap().get("type"), Some(&text("User")));
    assert_eq!(navigation.get("usable"), Some(&Json::Bool(true)));
}

#[test]
fn authoring_latest_transaction_trace_tracks_exact_applied_preview_and_context() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    assert!(session.take_applied_transaction().is_none());
    let revision = session.revision().unwrap();
    let commands = Json::Array(vec![set("pages/home.dsn#home@geometry.size.width", Json::Number(470.0))]);
    let preview = call(
        &mut session,
        "preview",
        vec![
            ("expected_revision", text(&revision)),
            ("commands", commands.clone()),
            ("selection", Json::Null),
        ],
    );
    assert!(session.take_applied_transaction().is_none());
    let token = result(&preview).get("proposal").unwrap().clone();
    result(&call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]));
    let transaction = session.take_applied_transaction().unwrap();
    assert!(transaction.commands.same(&wire::read_commands(&commands).unwrap()));
    assert_eq!(transaction.page.as_deref(), Some("pages/home.dsn"));
    assert_eq!(transaction.selection, None);
    assert!(transaction.atomic);
    let encoded = transaction.to_json().unwrap();
    let decoded = wire::read_commands(encoded.get("commands").unwrap()).unwrap();
    assert!(decoded.same(&transaction.commands));
    assert!(session.take_applied_transaction().is_none());
}

#[test]
fn authoring_trace_retains_noops_and_context_edits_but_reopen_clears_it() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let revision = session.revision().unwrap();
    result(&edit(
        &mut session,
        "apply",
        vec![set("pages/home.dsn#home@geometry.size.width", Json::Number(320.0))],
    ));
    assert_eq!(session.revision().unwrap(), revision);
    assert!(session.take_applied_transaction().is_some());
    result(&edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("pages/home.dsn#home/title"))])],
    ));
    let transaction = session.take_applied_transaction().unwrap();
    assert_eq!(transaction.selection, None, "trace records pre-command context");
    result(&edit(
        &mut session,
        "apply",
        vec![set("pages/home.dsn#home/title@content.text.value", text("Latest"))],
    ));
    let failed = call(
        &mut session,
        "apply",
        vec![("expected_revision", text("old")), ("commands", Json::Array(Vec::new()))],
    );
    assert_eq!(code(&failed), "stale-revision");
    let transaction = session.take_applied_transaction().unwrap();
    assert_eq!(transaction.selection.as_deref(), Some("pages/home.dsn#home/title"));
    result(&edit(&mut session, "apply", Vec::new()));
    let revision = session.revision().unwrap();
    result(&call(
        &mut session,
        "open",
        vec![
            ("expected_revision", text(&revision)),
            ("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(PAGE))])),
        ],
    ));
    assert!(session.take_applied_transaction().is_none());
}

#[test]
fn authoring_transaction_json_roundtrip_preserves_types_actions_declarations_and_literal_classes() {
    let line = |key| LineRef::from_identity(&format!("pages/home.dsn#home@{key}")).unwrap();
    let commands = [
        Command::CreateTyped(
            editor::CreateKind::ActionMember,
            "submit".into(),
            syntax::parse_type("list<{ title: text }>").unwrap(),
        ),
        Command::SetDeclaration(
            "types.dsn#type:Draft/field:title".into(),
            syntax::parse_type("text?").unwrap(),
        ),
        Command::Set(
            line("interaction.pointer.click"),
            syntax::parse_value("interaction.pointer.click", "set $enabled = true").unwrap(),
        ),
        Command::Set(
            line("state.local"),
            syntax::parse_value("state.local", "{ $enabled = false, $name: text }").unwrap(),
        ),
        Command::Set(
            line("identity.metadata"),
            syntax::parse_value("value", "{ z: red, a: \"red\", type: blue }").unwrap(),
        ),
        Command::Select(None),
        Command::SetEntry(None),
    ]
    .iter()
    .map(editor::command_value)
    .collect::<Vec<_>>();
    let transaction = CommandTransaction {
        commands: Value::list(commands),
        page: Some("pages/home.dsn".into()),
        selection: None,
        atomic: true,
    };
    let encoded = transaction.to_json().unwrap();
    assert!(encoded.to_text().contains("$type"));
    let transported = json::parse_bytes(encoded.to_text().as_bytes()).unwrap();
    let decoded = wire::read_commands(transported.get("commands").unwrap()).unwrap();
    assert!(decoded.same(&transaction.commands), "{decoded:#?}\n{:#?}", transaction.commands);
    let explicit_none_type = Value::record(
        [
            ("op".into(), Value::symbol("select")),
            ("target".into(), Value::None),
            ("type".into(), Value::None),
        ]
        .into_iter()
        .collect::<Record>(),
    );
    let transaction = CommandTransaction {
        commands: Value::list(vec![explicit_none_type]),
        page: None,
        selection: None,
        atomic: true,
    };
    let encoded = transaction.to_json().unwrap();
    assert!(wire::read_commands(encoded.get("commands").unwrap()).unwrap().same(&transaction.commands));
}

#[test]
fn authoring_transaction_replays_unused_plain_type_fields_without_reparsing_them_as_types() {
    for dormant_type in [
        text("ignored"),
        Json::Number(17.0),
        Json::Bool(true),
        object(vec![("$type", text("?"))]),
        Json::Array(vec![
            text("ignored"),
            object(vec![
                ("symbol", object(vec![("$desen", text("red"))])),
                ("type", object(vec![("$type", text("text"))])),
            ]),
        ]),
    ] {
        let mut session = Session::new();
        result(&open(&mut session, Vec::new()));
        let command = object(vec![
            ("op", text("set")),
            ("target", text("pages/home.dsn#home@geometry.size.width")),
            ("value", Json::Number(480.0)),
            ("type", dormant_type),
        ]);
        let accepted = edit(&mut session, "apply", vec![command]);
        let accepted = result(&accepted);
        let transaction = session.take_applied_transaction().unwrap();
        let trace = transaction.to_json().unwrap();
        let decoded = wire::read_commands(trace.get("commands").unwrap()).unwrap();
        assert!(decoded.same(&transaction.commands));

        let mut replay = Session::new();
        result(&open(&mut replay, Vec::new()));
        let revision = replay.revision().unwrap();
        let replayed = call(
            &mut replay,
            "apply",
            vec![
                ("expected_revision", text(&revision)),
                ("commands", trace.get("commands").unwrap().clone()),
                ("page", trace.get("page").unwrap().clone()),
                ("selection", trace.get("selection").unwrap().clone()),
                ("atomic", trace.get("atomic").unwrap().clone()),
            ],
        );
        assert_eq!(result(&replayed), accepted);
    }
}

#[test]
fn authoring_request_ids_reject_unsafe_or_nondecimal_numbers_before_any_edit() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let revision = session.revision().unwrap();
    let before = session.document().unwrap().clone();
    for id in [
        "9007199254740993",
        "9007199254740992",
        "-9007199254740993",
        "0.5",
        "1.0000000000000001",
        "1e0",
        "1e-400",
        "-0",
    ] {
        let request = format!(
            r#"{{"api":1,"method":"apply","id":{id},"expected_revision":"{revision}","commands":[{{"op":"set","target":"pages/home.dsn#home@geometry.size.width","value":999}}]}}"#
        );
        let response = json::parse(&session.handle_json(&request)).unwrap();
        assert_eq!(code(&response), "invalid-request", "{id}");
        assert_eq!(response.get("id"), Some(&Json::Null), "{id}");
        assert_eq!(session.revision().as_deref(), Some(revision.as_str()));
        assert!(session.document().unwrap().same(&before));
        assert!(session.take_applied_transaction().is_none());
    }
    for id in [Json::Number(9_007_199_254_740_992.0), Json::Number(1.5), Json::Number(f64::NAN)] {
        let response = session.handle(&object(vec![
            ("api", Json::Number(1.0)),
            ("method", text("capabilities")),
            ("id", id),
        ]));
        assert_eq!(code(&response), "invalid-request");
        assert_eq!(response.get("id"), Some(&Json::Null));
    }
}

#[test]
fn authoring_safe_scalar_ids_echo_exactly_without_restricting_command_numbers() {
    let mut session = Session::new();
    for id in
        ["0", "1", "-1", "9007199254740991", "-9007199254740991", "true", "false", "null", "\"request-1\""]
    {
        let request = format!(r#"{{"api":1,"method":"capabilities","id":{id}}}"#);
        let response = json::parse(&session.handle_json(&request)).unwrap();
        result(&response);
        assert_eq!(response.get("id").unwrap().to_text(), id);
    }
    result(&open(&mut session, Vec::new()));
    let revision = session.revision().unwrap();
    let request = format!(
        r#"{{"api":1,"method":"apply","expected_revision":"{revision}","commands":[{{"op":"set","target":"pages/home.dsn#home@geometry.size.width","value":480,"type":[{{"id":9007199254740993}},1e0]}}],"i\u0064":7}}"#
    );
    let response = json::parse(&session.handle_json(&request)).unwrap();
    assert_eq!(response.get("id"), Some(&Json::Number(7.0)));
    assert!(source(result(&response), "pages/home.dsn").contains("geometry.size.width: 480"));
}

fn add(at: &str, target: &str, name: Option<&str>) -> Json {
    let mut fields =
        vec![("op", text("add")), ("placement", object(vec![("at", text(at)), ("target", text(target))]))];
    if let Some(name) = name {
        fields.push(("name", text(name)));
    }
    object(fields)
}

fn reviewed(session: &mut Session) -> Json {
    result(&call(session, "review", Vec::new())).clone()
}

fn findings(review: &Json) -> &[Json] {
    match review.get("findings") {
        Some(Json::Array(findings)) => findings,
        _ => panic!("no findings: {}", review.to_text()),
    }
}

fn codes(review: &Json) -> Vec<&str> {
    findings(review)
        .iter()
        .map(|finding| match finding.get("code") {
            Some(Json::String(code)) => code.as_str(),
            _ => panic!("no code: {}", finding.to_text()),
        })
        .collect()
}

#[test]
fn authoring_review_of_an_unchanged_document_has_no_findings() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let review = reviewed(&mut session);
    assert!(findings(&review).is_empty(), "{}", review.to_text());
    assert_eq!(review.get("blocking"), Some(&Json::Bool(false)));
    result(&edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("pages/home.dsn#home/title"))])],
    ));
    let review = reviewed(&mut session);
    assert!(findings(&review).is_empty(), "{}", review.to_text());
}

#[test]
fn authoring_review_blocks_an_add_without_an_explicit_name() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    result(&edit(&mut session, "apply", vec![add("inside", "pages/home.dsn#home", None)]));
    let review = reviewed(&mut session);
    assert_eq!(codes(&review), ["unnamed-add"], "{}", review.to_text());
    let finding = &findings(&review)[0];
    assert_eq!(finding.get("identity"), Some(&text("pages/home.dsn#home")));
    assert_eq!(finding.get("blocking"), Some(&Json::Bool(true)));
    assert_eq!(review.get("blocking"), Some(&Json::Bool(true)));

    let mut named = Session::new();
    result(&open(&mut named, Vec::new()));
    result(&edit(&mut named, "apply", vec![add("inside", "pages/home.dsn#home", Some("subtitle"))]));
    let review = reviewed(&mut named);
    assert!(codes(&review).is_empty(), "{}", review.to_text());
    assert_eq!(review.get("blocking"), Some(&Json::Bool(false)));
}

#[test]
fn authoring_review_blocks_a_rename_without_a_name_and_closes_no_checkpoint() {
    // A rename without a name takes the engine's name (08 §8.3), like an
    // unnamed add or create.
    let title = "pages/home.dsn#home/title";
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let nameless = object(vec![("op", text("rename")), ("target", text(title))]);
    result(&edit(&mut session, "apply", vec![nameless]));
    let review = reviewed(&mut session);
    assert_eq!(codes(&review), ["unnamed-add"], "{}", review.to_text());
    let finding = &findings(&review)[0];
    assert_eq!(finding.get("identity"), Some(&text(title)));
    assert_eq!(finding.get("blocking"), Some(&Json::Bool(true)));
    let blocked = journal(&mut session, None);
    assert!(checkpoints(&blocked).is_empty(), "{}", blocked.to_text());
    assert_eq!(fields_of(list(pending(&blocked), "blocking"), "code"), ["unnamed-add"]);

    let mut named = Session::new();
    result(&open(&mut named, Vec::new()));
    result(&edit(&mut named, "apply", vec![rename(title, "heading")]));
    let review = reviewed(&mut named);
    assert!(codes(&review).is_empty(), "{}", review.to_text());
    let closed = journal(&mut named, None);
    assert_eq!(checkpoints(&closed).len(), 1, "{}", closed.to_text());
}

#[test]
fn authoring_review_names_an_unnamed_record_by_what_its_op_names() {
    // Every `desen::Command` has a `target` field; `add` and `create`
    // accept one unused. The finding names what the op names: an `add`'s
    // placement target, a `rename`'s target, and nothing for a `create`.
    let home = "pages/home.dsn#home";
    let title = "pages/home.dsn#home/title";
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let stray_add = object(vec![
        ("op", text("add")),
        ("target", text(title)),
        ("placement", object(vec![("at", text("inside")), ("target", text(home))])),
    ]);
    let stray_create = object(vec![("op", text("create")), ("kind", text("page")), ("target", text(home))]);
    let nameless = object(vec![("op", text("rename")), ("target", text(title))]);
    result(&edit(&mut session, "apply", vec![stray_add, stray_create, nameless]));
    let review = reviewed(&mut session);
    assert_eq!(codes(&review), ["unnamed-add"; 3], "{}", review.to_text());
    let identities = findings(&review).iter().map(|finding| finding.get("identity")).collect::<Vec<_>>();
    assert_eq!(
        identities,
        [Some(&text(home)), Some(&Json::Null), Some(&text(title))],
        "{}",
        review.to_text()
    );
}

#[test]
fn authoring_review_groups_new_subtrees_of_one_structure_until_they_are_instances() {
    let form = "pages/home.dsn#home/form";
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let mut commands = vec![add("inside", "pages/home.dsn#home", Some("form"))];
    for (field, label) in [("email", "Email"), ("password", "Password")] {
        commands.push(add("inside", form, Some(field)));
        commands.push(add("inside", &format!("{form}/{field}"), Some("caption")));
        commands.push(set(&format!("{form}/{field}/caption@content.text.value"), text(label)));
    }
    result(&edit(&mut session, "apply", commands));
    let review = reviewed(&mut session);
    assert_eq!(codes(&review), ["repeated-structure"], "{}", review.to_text());
    let group = &findings(&review)[0];
    assert_eq!(group.get("identity"), Some(&text(&format!("{form}/email"))));
    assert_eq!(group.get("related"), Some(&Json::Array(vec![text(&format!("{form}/password"))])));
    assert!(group.to_text().contains("caption@content.text.value"), "{}", group.to_text());

    let template = "thing field\n  structure.template: true\n  structure.parameters: { $label: text }\n\n  thing caption\n    content.text.value: $label\n";
    let mut placed = Session::new();
    result(&open(&mut placed, vec![("templates/field.dsn", text(template))]));
    let mut commands = vec![add("inside", "pages/home.dsn#home", Some("form"))];
    for (field, label) in [("email", "Email"), ("password", "Password")] {
        commands.push(add("inside", form, Some(field)));
        commands.push(set(
            &format!("{form}/{field}@structure.instance"),
            object(vec![("$desen", text("field"))]),
        ));
        commands.push(set(&format!("{form}/{field}@label"), text(label)));
    }
    result(&edit(&mut placed, "apply", commands));
    let review = reviewed(&mut placed);
    assert!(codes(&review).is_empty(), "{}", review.to_text());
}

#[test]
fn authoring_review_finds_a_new_subtree_that_writes_out_a_template() {
    let template =
        "thing card\n  structure.template: true\n\n  thing caption\n    content.text.value: \"Label\"\n";
    let mut session = Session::new();
    result(&open(&mut session, vec![("templates/card.dsn", text(template))]));
    result(&edit(
        &mut session,
        "apply",
        vec![
            add("inside", "pages/home.dsn#home", Some("notice")),
            add("inside", "pages/home.dsn#home/notice", Some("caption")),
            set("pages/home.dsn#home/notice/caption@content.text.value", text("Saved")),
        ],
    ));
    let review = reviewed(&mut session);
    assert_eq!(codes(&review), ["template-match"], "{}", review.to_text());
    let finding = &findings(&review)[0];
    assert_eq!(finding.get("identity"), Some(&text("pages/home.dsn#home/notice")));
    assert_eq!(finding.get("related"), Some(&Json::Array(vec![text("templates/card.dsn#card")])));
    assert_eq!(review.get("blocking"), Some(&Json::Bool(true)));
}

#[test]
fn authoring_review_blocks_new_constant_spread_but_not_data_spread() {
    let badge = "pages/home.dsn#home/badge";
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    result(&edit(
        &mut session,
        "apply",
        vec![
            add("inside", "pages/home.dsn#home", Some("badge")),
            set(
                &format!("{badge}@structure.spread"),
                object(vec![("$desen", text("{ appearance.fill.color: #FFFFFF }"))]),
            ),
        ],
    ));
    let review = reviewed(&mut session);
    assert_eq!(codes(&review), ["literal-spread"], "{}", review.to_text());
    let finding = &findings(&review)[0];
    assert_eq!(finding.get("identity"), Some(&text(&format!("{badge}@structure.spread"))));
    assert!(finding.to_text().contains("D2113"), "{}", finding.to_text());

    let mut data = Session::new();
    result(&open(&mut data, Vec::new()));
    result(&edit(
        &mut data,
        "apply",
        vec![
            add("inside", "pages/home.dsn#home", Some("badge")),
            set(&format!("{badge}@state.local"), object(vec![("$desen", text("{ $props: map<any> = {} }"))])),
            set(&format!("{badge}@structure.spread"), object(vec![("$desen", text("$props"))])),
        ],
    ));
    let review = reviewed(&mut data);
    assert!(codes(&review).is_empty(), "{}", review.to_text());
}

/// A page whose `badge` already writes constants as a literal spread map
/// (D2113), and whose two cards already share one structure.
const REVIEWED_PAGE: &str = "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n\n  thing list\n    thing first\n      thing caption\n        content.text.value: \"One\"\n\n    thing second\n      thing caption\n        content.text.value: \"Two\"\n\n    thing badge\n      structure.spread: { appearance.fill.color: #FFFFFF, content.text.value: \"Hi\" }\n\n  thing panel\n";

fn open_reviewed(session: &mut Session) {
    let files = object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(REVIEWED_PAGE))]);
    result(&call(session, "open", vec![("files", files)]));
    let check = result(&call(session, "check", Vec::new())).to_text();
    assert!(check.contains("D2113"), "{check}");
    assert!(codes(&reviewed(session)).is_empty());
}

fn rename(target: &str, name: &str) -> Json {
    object(vec![("op", text("rename")), ("target", text(target)), ("name", text(name))])
}

#[test]
fn authoring_review_keeps_a_baseline_spread_only_while_its_map_is_unchanged() {
    let spread = "pages/home.dsn#home/list/badge@structure.spread";
    let mut session = Session::new();
    open_reviewed(&mut session);
    result(&edit(
        &mut session,
        "apply",
        vec![set("pages/home.dsn#home@geometry.size.width", Json::Number(480.0))],
    ));
    let review = reviewed(&mut session);
    assert!(codes(&review).is_empty(), "{}", review.to_text());

    for map in [
        "{ appearance.fill.color: #FFFFFF, content.text.value: \"Hi\", appearance.border.radius.top: 4 }",
        "{ appearance.fill.color: #000000, content.text.value: \"Hi\" }",
        "{ appearance.fill.color: #FFFFFF }",
    ] {
        let mut session = Session::new();
        open_reviewed(&mut session);
        result(&edit(&mut session, "apply", vec![set(spread, object(vec![("$desen", text(map))]))]));
        let check = result(&call(&mut session, "check", Vec::new())).to_text();
        assert!(check.contains("D2113"), "{map}: {check}");
        let review = reviewed(&mut session);
        assert_eq!(codes(&review), ["literal-spread"], "{map}: {}", review.to_text());
        assert_eq!(findings(&review)[0].get("identity"), Some(&text(spread)), "{map}");
        assert_eq!(review.get("blocking"), Some(&Json::Bool(true)), "{map}");
    }
}

#[test]
fn authoring_review_follows_baseline_nodes_through_page_and_ancestor_moves() {
    let moved = object(vec![
        ("op", text("move")),
        ("target", text("pages/home.dsn#home/list")),
        ("placement", object(vec![("at", text("inside")), ("target", text("pages/home.dsn#home/panel"))])),
    ]);
    for commands in [
        vec![rename("pages/home.dsn", "main")],
        vec![rename("pages/home.dsn#home/list", "items")],
        vec![moved],
        vec![rename("pages/home.dsn#home/list", "items"), rename("pages/home.dsn", "main")],
    ] {
        let mut session = Session::new();
        open_reviewed(&mut session);
        let changed = edit(&mut session, "apply", commands.clone());
        result(&changed);
        let review = reviewed(&mut session);
        assert!(codes(&review).is_empty(), "{}: {}", Json::Array(commands).to_text(), review.to_text());
    }
}

#[test]
fn authoring_review_follows_moves_accepted_through_preview_and_completion() {
    let mut session = Session::new();
    open_reviewed(&mut session);
    let revision = session.revision().unwrap();
    let completed = call(
        &mut session,
        "complete",
        vec![
            ("expected_revision", text(&revision)),
            ("input", text("<name>")),
            ("text", text("main")),
            ("query", object(vec![("name", text("rename-name")), ("target", text("pages/home.dsn"))])),
        ],
    );
    let token = result(&completed).get("proposal").unwrap().clone();
    result(&call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]));
    let previewed = edit(&mut session, "preview", vec![rename("pages/main.dsn#home/list", "items")]);
    let token = result(&previewed).get("proposal").unwrap().clone();
    let revision = session.revision().unwrap();
    result(&call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]));
    assert!(
        source(result(&call(&mut session, "inspect", Vec::new())), "pages/main.dsn").contains("thing items")
    );
    let review = reviewed(&mut session);
    assert!(codes(&review).is_empty(), "{}", review.to_text());
}

#[test]
fn authoring_review_still_groups_new_duplicates_beside_renamed_ones() {
    let form = "pages/main.dsn#home/form";
    let mut session = Session::new();
    open_reviewed(&mut session);
    result(&edit(&mut session, "apply", vec![rename("pages/home.dsn", "main")]));
    let mut commands = vec![add("inside", "pages/main.dsn#home", Some("form"))];
    for (field, label) in [("email", "Email"), ("password", "Password")] {
        commands.push(add("inside", form, Some(field)));
        commands.push(add("inside", &format!("{form}/{field}"), Some("caption")));
        commands.push(set(&format!("{form}/{field}/caption@content.text.value"), text(label)));
    }
    result(&edit(&mut session, "apply", commands));
    let review = reviewed(&mut session);
    assert_eq!(codes(&review), ["repeated-structure"], "{}", review.to_text());
    let group = &findings(&review)[0];
    assert_eq!(group.get("identity"), Some(&text(&format!("{form}/email"))));
    assert_eq!(group.get("related"), Some(&Json::Array(vec![text(&format!("{form}/password"))])));
}

#[test]
fn authoring_review_does_not_take_a_reused_name_for_the_node_that_had_it() {
    let list = "pages/home.dsn#home/list";
    let mut session = Session::new();
    open_reviewed(&mut session);
    result(&edit(
        &mut session,
        "apply",
        vec![
            rename(&format!("{list}/first"), "one"),
            rename(&format!("{list}/second"), "two"),
            add("inside", list, Some("first")),
            add("inside", list, Some("second")),
        ],
    ));
    result(&edit(
        &mut session,
        "apply",
        vec![rename(&format!("{list}/first"), "third"), rename(&format!("{list}/second"), "fourth")],
    ));
    let review = reviewed(&mut session);
    assert!(codes(&review).is_empty(), "{}", review.to_text());
}

/// A page whose `panel` holds a `field` that a `caption` outside it names.
const SCOPED_PAGE: &str = "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n\n  thing panel\n\n    thing field\n      content.text.value: \"Field\"\n\n  thing caption\n    accessibility.relations.labelled-by: @field\n";
const CARD: &str =
    "thing card\n  structure.template: true\n\n  thing label\n    content.text.value: \"Card\"\n";
const EMPTY_MANIFEST: &str = "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n";

fn texts(items: &[&str]) -> Json {
    Json::Array(items.iter().map(|item| text(item)).collect())
}

fn work_scope(mode: &str, roots: Option<&[&str]>, additions: Option<&[&str]>) -> Json {
    let mut fields = vec![("mode", text(mode))];
    if let Some(roots) = roots {
        fields.push(("roots", texts(roots)));
    }
    if let Some(additions) = additions {
        fields.push(("additions", texts(additions)));
    }
    object(fields)
}

fn open_scoped(session: &mut Session, scope: Json, files: Vec<(&str, Json)>) -> Json {
    call(session, "open", vec![("files", object(files)), ("scope", scope)])
}

fn scoped_files(page: &str) -> Vec<(&'static str, Json)> {
    vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(page)), ("templates/card.dsn", text(CARD))]
}

fn create(kind: &str, name: &str) -> Json {
    object(vec![("op", text("create")), ("kind", text(kind)), ("name", text(name))])
}

fn move_inside(target: &str, parent: &str) -> Json {
    object(vec![
        ("op", text("move")),
        ("target", text(target)),
        ("placement", object(vec![("at", text("inside")), ("target", text(parent))])),
    ])
}

fn delete(target: &str) -> Json {
    object(vec![("op", text("delete")), ("target", text(target))])
}

fn word(value: Option<&Json>) -> String {
    match value {
        Some(Json::String(word)) => word.clone(),
        other => panic!("not a text: {other:?}"),
    }
}

/// The `(change, identity)` pairs of an `out-of-scope` refusal.
fn out_of_scope(response: &Json) -> BTreeSet<(String, String)> {
    assert_eq!(code(response), "out-of-scope", "{}", response.to_text());
    let Some(Json::Array(findings)) = response.get("error").unwrap().get("diagnostics") else {
        panic!("no findings: {}", response.to_text())
    };
    findings
        .iter()
        .map(|finding| {
            assert_eq!(finding.get("code"), Some(&text("out-of-scope")), "{}", finding.to_text());
            assert!(matches!(finding.get("reason"), Some(Json::String(reason)) if !reason.is_empty()));
            (word(finding.get("change")), word(finding.get("identity")))
        })
        .collect()
}

fn changes(items: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    items.iter().map(|(change, identity)| (change.to_string(), identity.to_string())).collect()
}

#[test]
fn authoring_new_scope_lets_later_checkpoints_edit_what_earlier_ones_made() {
    let mut session = Session::new();
    result(&open_scoped(&mut session, work_scope("new", Some(&[]), None), scoped_files(PAGE)));
    result(&edit(&mut session, "apply", vec![create("page", "landing")]));
    result(&edit(
        &mut session,
        "apply",
        vec![
            add("area", "pages/landing.dsn", Some("hero")),
            add("inside", "pages/landing.dsn#hero", Some("headline")),
            set("pages/landing.dsn#hero/headline@content.text.value", text("Welcome")),
        ],
    ));
    let third = edit(
        &mut session,
        "apply",
        vec![set("pages/landing.dsn#hero/headline@content.text.value", text("Hello"))],
    );
    assert!(source(result(&third), "pages/landing.dsn").contains("content.text.value: \"Hello\""));

    let line = "templates/card.dsn#card/label@content.text.value";
    let revision = session.revision().unwrap();
    for _ in 0..2 {
        let refused = edit(&mut session, "apply", vec![set(line, text("Changed"))]);
        assert_eq!(out_of_scope(&refused), changes(&[("changed", line)]));
        assert_eq!(session.revision().unwrap(), revision);
    }
    let inside = edit(&mut session, "apply", vec![add("inside", "templates/card.dsn#card", Some("badge"))]);
    assert_eq!(out_of_scope(&inside), changes(&[("added", "templates/card.dsn#card/badge")]));
    let page =
        edit(&mut session, "preview", vec![set("pages/home.dsn#home/title@content.text.value", text("X"))]);
    assert_eq!(out_of_scope(&page), changes(&[("changed", "pages/home.dsn#home/title@content.text.value")]));
    assert_eq!(session.revision().unwrap(), revision);
    let current = call(&mut session, "inspect", Vec::new());
    assert!(source(result(&current), "templates/card.dsn").contains("\"Card\""));
}

#[test]
fn authoring_new_scope_on_an_empty_project_sets_the_entry_to_an_owned_screen() {
    let files = || vec![("package.dsn", text(EMPTY_MANIFEST)), ("pages/page-1.dsn", text("page page-1\n"))];
    let screen = |page: &str| {
        vec![
            add("area", page, Some("start")),
            set(&format!("{page}#start@geometry.size.width"), Json::Number(390.0)),
            set(&format!("{page}#start@geometry.size.height"), Json::Number(844.0)),
            set(&format!("{page}#start@structure.screen"), Json::Bool(true)),
        ]
    };
    let entry = object(vec![("op", text("set-entry")), ("target", text("start"))]);

    let mut session = Session::new();
    let skeleton = work_scope("new", Some(&["package.dsn#manifest", "pages/page-1.dsn"]), None);
    result(&open_scoped(&mut session, skeleton, files()));
    result(&edit(&mut session, "apply", screen("pages/page-1.dsn")));
    let entered = edit(&mut session, "apply", vec![entry.clone()]);
    assert!(source(result(&entered), "package.dsn").contains("entry: start"));

    let mut session = Session::new();
    result(&open_scoped(&mut session, work_scope("new", Some(&[]), None), files()));
    let refused = edit(&mut session, "apply", screen("pages/page-1.dsn"));
    assert!(out_of_scope(&refused).contains(&("added".to_string(), "pages/page-1.dsn#start".to_string())));
    result(&edit(&mut session, "apply", vec![create("page", "welcome")]));
    result(&edit(&mut session, "apply", screen("pages/welcome.dsn")));
    let refused = edit(&mut session, "apply", vec![entry]);
    assert_eq!(out_of_scope(&refused), changes(&[("added", "package.dsn#manifest/option:entry")]));
}

#[test]
fn authoring_selection_scope_refuses_every_structural_effect_outside_its_roots() {
    let mut session = Session::new();
    let scope = work_scope("selection", Some(&["pages/home.dsn#home/panel"]), None);
    result(&open_scoped(&mut session, scope, scoped_files(SCOPED_PAGE)));
    let field = "pages/home.dsn#home/panel/field";
    result(&edit(&mut session, "apply", vec![set(&format!("{field}@content.text.value"), text("Typed"))]));

    let revision = session.revision().unwrap();
    let renamed = edit(&mut session, "apply", vec![rename(field, "input")]);
    assert_eq!(
        out_of_scope(&renamed),
        changes(&[("changed", "pages/home.dsn#home/caption@accessibility.relations.labelled-by")])
    );
    // `panel` loses the child, inside the root; `home` gains it, outside.
    let moved = edit(&mut session, "apply", vec![move_inside(field, "pages/home.dsn#home")]);
    assert_eq!(
        out_of_scope(&moved),
        changes(&[
            ("added", "pages/home.dsn#home/field"),
            ("added", "pages/home.dsn#home/field@content.text.value"),
            ("changed", "pages/home.dsn#home"),
        ])
    );
    let deleted = edit(&mut session, "apply", vec![delete("pages/home.dsn#home/caption")]);
    assert_eq!(
        out_of_scope(&deleted),
        changes(&[
            ("removed", "pages/home.dsn#home/caption"),
            ("removed", "pages/home.dsn#home/caption@accessibility.relations.labelled-by"),
        ])
    );
    let template = edit(
        &mut session,
        "apply",
        vec![set("templates/card.dsn#card/label@content.text.value", text("Changed"))],
    );
    assert_eq!(
        out_of_scope(&template),
        changes(&[("changed", "templates/card.dsn#card/label@content.text.value")])
    );
    assert_eq!(session.revision().unwrap(), revision);

    result(&edit(&mut session, "apply", vec![create("template", "badge")]));
    result(&edit(
        &mut session,
        "apply",
        vec![set("templates/badge.dsn#badge@geometry.size.width", Json::Number(40.0))],
    ));
    result(&edit(&mut session, "apply", vec![create("type", "Draft")]));
    let title = set("types.dsn#type:Draft/field:title", object(vec![("$type", text("text"))]));
    result(&edit(&mut session, "apply", vec![title]));
    let page = edit(&mut session, "apply", vec![create("page", "extra")]);
    assert_eq!(out_of_scope(&page), changes(&[("added", "pages/extra.dsn#page:extra")]));

    let revision = session.revision().unwrap();
    let inside =
        edit(&mut session, "preview", vec![set(&format!("{field}@content.text.value"), text("Kept"))]);
    let token = result(&inside).get("proposal").unwrap().clone();
    let outside = edit(&mut session, "preview", vec![delete("pages/home.dsn#home/caption")]);
    assert!(
        out_of_scope(&outside).contains(&("removed".to_string(), "pages/home.dsn#home/caption".to_string()))
    );
    assert!(outside.get("result").is_none());
    let applied =
        call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]);
    assert!(source(result(&applied), "pages/home.dsn").contains("\"Kept\""));
}

#[test]
fn authoring_open_validates_and_locks_the_work_scope() {
    let mut session = Session::new();
    let capabilities = result(&call(&mut session, "capabilities", Vec::new())).clone();
    assert_eq!(
        capabilities.get("work_scope"),
        Some(&object(vec![
            ("modes", texts(&["new", "existing", "selection"])),
            ("additions", texts(&["page", "template", "type", "collection", "token"])),
        ]))
    );
    let invalid = [
        (work_scope("selection", Some(&["pages/home.dsn#home/missing"]), None), "unknown-scope-target"),
        (work_scope("new", Some(&["templates/missing.dsn"]), None), "unknown-scope-target"),
        (work_scope("selection", Some(&["pages/home.dsn#home"]), Some(&["page"])), "invalid-scope"),
        (work_scope("selection", None, None), "invalid-scope"),
        (work_scope("selection", Some(&[]), None), "invalid-scope"),
        (work_scope("nearby", None, None), "invalid-scope"),
        (work_scope("existing", Some(&["pages/home.dsn"]), None), "invalid-scope"),
        (work_scope("new", None, Some(&["screen"])), "invalid-scope"),
        (work_scope("new", None, Some(&["page", "page"])), "invalid-scope"),
        (object(vec![("mode", text("new")), ("owned", texts(&["pages/home.dsn"]))]), "invalid-scope"),
        (text("existing"), "invalid-scope"),
    ];
    for (scope, expected) in invalid {
        let refused = open_scoped(&mut session, scope.clone(), scoped_files(SCOPED_PAGE));
        assert_eq!(code(&refused), expected, "{}", scope.to_text());
        assert_eq!(session.revision(), None);
    }

    let scope = work_scope("selection", Some(&["pages/home.dsn#home/panel", "templates/card.dsn"]), None);
    let opened = result(&open_scoped(&mut session, scope, scoped_files(SCOPED_PAGE))).clone();
    let reported = object(vec![
        ("mode", text("selection")),
        ("roots", texts(&["pages/home.dsn#home/panel", "templates/card.dsn"])),
        ("additions", texts(&["template", "type", "collection", "token"])),
    ]);
    assert_eq!(opened.get("scope"), Some(&reported));
    assert_eq!(result(&call(&mut session, "inspect", Vec::new())).get("scope"), Some(&reported));
    let revision = session.revision().unwrap();
    for scope in [Some(work_scope("existing", None, None)), None] {
        let mut fields =
            vec![("expected_revision", text(&revision)), ("files", object(scoped_files(SCOPED_PAGE)))];
        fields.extend(scope.map(|scope| ("scope", scope)));
        assert_eq!(code(&call(&mut session, "open", fields)), "scope-locked");
        assert_eq!(session.revision().unwrap(), revision);
    }
    assert_eq!(result(&call(&mut session, "inspect", Vec::new())).get("scope"), Some(&reported));
}

#[test]
fn authoring_scope_findings_are_the_structural_difference_of_every_command_kind() {
    let page = "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  accessibility.relations.labelled-by: @title\n\n  thing title\n    content.text.value: \"Original\"\n\n  thing panel\n";
    let home = "pages/home.dsn#home";
    let title = "pages/home.dsn#home/title";
    let text_line = "pages/home.dsn#home/title@content.text.value";
    let cases = vec![
        (vec![set(text_line, text("Changed"))], vec![("changed", text_line)]),
        (
            vec![object(vec![("op", text("remove")), ("target", text(text_line))])],
            vec![("removed", text_line)],
        ),
        (
            vec![add("inside", "pages/home.dsn#home/panel", None)],
            vec![("added", "pages/home.dsn#home/panel/thing-1")],
        ),
        (vec![add("inside", home, Some("badge"))], vec![("added", "pages/home.dsn#home/badge")]),
        (
            vec![move_inside(title, "pages/home.dsn#home/panel")],
            vec![
                ("removed", title),
                ("removed", text_line),
                ("added", "pages/home.dsn#home/panel/title"),
                ("added", "pages/home.dsn#home/panel/title@content.text.value"),
                ("changed", home),
                ("changed", "pages/home.dsn#home/panel"),
            ],
        ),
        (vec![delete("pages/home.dsn#home/panel")], vec![("removed", "pages/home.dsn#home/panel")]),
        (
            vec![rename(title, "heading")],
            vec![
                ("removed", title),
                ("removed", text_line),
                ("added", "pages/home.dsn#home/heading"),
                ("added", "pages/home.dsn#home/heading@content.text.value"),
                ("changed", "pages/home.dsn#home@accessibility.relations.labelled-by"),
            ],
        ),
        (vec![create("page", "extra")], vec![("added", "pages/extra.dsn#page:extra")]),
        (
            vec![create("template", "badge")],
            vec![
                ("added", "templates/badge.dsn#badge"),
                ("added", "templates/badge.dsn#badge@structure.template"),
            ],
        ),
        (vec![create("type", "Draft")], vec![("added", "types.dsn#type:Draft")]),
        (
            vec![object(vec![
                ("op", text("place")),
                ("target", text(home)),
                ("x", Json::Number(10.0)),
                ("y", Json::Number(20.0)),
            ])],
            vec![("added", "pages/home.dsn#page:home@placements:home")],
        ),
        (
            vec![object(vec![("op", text("set-entry"))])],
            vec![("removed", "package.dsn#manifest/option:entry")],
        ),
        (
            vec![set("types.dsn#type:Item/field:title", object(vec![("$type", text("text"))]))],
            vec![("added", "types.dsn#type:Item/field:title")],
        ),
        (
            vec![set(text_line, text("Changed")), add("inside", "pages/home.dsn#home/panel", Some("note"))],
            vec![("changed", text_line), ("added", "pages/home.dsn#home/panel/note")],
        ),
    ];
    for (commands, expected) in cases {
        let mut session = Session::new();
        let files = vec![
            ("package.dsn", text(MANIFEST)),
            ("pages/home.dsn", text(page)),
            ("pages/other.dsn", text("page other\n")),
            ("types.dsn", text("type Item\n  id: number\n")),
        ];
        result(&open_scoped(
            &mut session,
            work_scope("selection", Some(&["pages/other.dsn"]), Some(&[])),
            files,
        ));
        let revision = session.revision().unwrap();
        let refused = edit(&mut session, "preview", commands.clone());
        assert_eq!(out_of_scope(&refused), changes(&expected), "{}", Json::Array(commands).to_text());
        assert_eq!(session.revision().unwrap(), revision);
    }
}

#[test]
fn authoring_existing_scope_accepts_the_edits_a_narrower_scope_refuses() {
    let mut plain = Session::new();
    assert_eq!(result(&open(&mut plain, Vec::new())).get("scope"), Some(&Json::Null));

    let mut session = Session::new();
    let opened =
        result(&open_scoped(&mut session, work_scope("existing", None, None), scoped_files(SCOPED_PAGE)))
            .clone();
    assert_eq!(
        opened.get("scope"),
        Some(&object(vec![("mode", text("existing")), ("roots", Json::Null), ("additions", Json::Null)]))
    );
    let field = "pages/home.dsn#home/panel/field";
    for commands in [
        vec![set("templates/card.dsn#card/label@content.text.value", text("Changed"))],
        vec![rename(field, "input")],
        vec![move_inside("pages/home.dsn#home/panel/input", "pages/home.dsn#home")],
        vec![delete("pages/home.dsn#home/caption")],
        vec![create("page", "extra"), create("template", "badge"), create("type", "Draft")],
        vec![object(vec![("op", text("set-entry"))])],
    ] {
        let accepted = edit(&mut session, "apply", commands.clone());
        assert_eq!(
            accepted.get("ok"),
            Some(&Json::Bool(true)),
            "{}: {}",
            Json::Array(commands).to_text(),
            accepted.to_text()
        );
    }
    let current = result(&call(&mut session, "inspect", Vec::new())).clone();
    assert!(source(&current, "templates/card.dsn").contains("\"Changed\""));
    assert!(source(&current, "pages/home.dsn").contains("thing input"));
    assert!(!source(&current, "package.dsn").contains("entry:"));
}

#[test]
fn authoring_scope_follows_a_renamed_page_without_owning_its_baseline_nodes() {
    let page = "page start\n\nthing intro\n  content.text.value: \"Hi\"\n";
    let files = vec![("package.dsn", text(EMPTY_MANIFEST)), ("pages/start.dsn", text(page))];
    let mut session = Session::new();
    let roots = ["pages/start.dsn#page:start", "pages/start.dsn#intro"];
    result(&open_scoped(&mut session, work_scope("new", Some(&roots), None), files));
    let before = edit(&mut session, "apply", vec![add("area", "pages/start.dsn", Some("extra"))]);
    assert_eq!(out_of_scope(&before), changes(&[("added", "pages/start.dsn#extra")]));
    result(&edit(&mut session, "apply", vec![rename("pages/start.dsn", "welcome")]));
    let intro =
        edit(&mut session, "apply", vec![set("pages/welcome.dsn#intro@content.text.value", text("Hello"))]);
    assert!(source(result(&intro), "pages/welcome.dsn").contains("\"Hello\""));
    let after = edit(&mut session, "apply", vec![add("area", "pages/welcome.dsn", Some("extra"))]);
    assert_eq!(out_of_scope(&after), changes(&[("added", "pages/welcome.dsn#extra")]));
}

/// A page whose `panel` and `side` name nothing outside them. `side` is the
/// last child, so an `add` puts a new `side` where the old one was.
const SELECTED_PAGE: &str = "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n\n  thing panel\n\n    thing field\n      content.text.value: \"Field\"\n\n  thing side\n\n    thing note\n      content.text.value: \"Note\"\n";
const PANEL: &str = "pages/home.dsn#home/panel";
const SIDE: &str = "pages/home.dsn#home/side";
const NOTE_LINE: &str = "pages/home.dsn#home/side/note@content.text.value";

fn open_selected(session: &mut Session) {
    let scope = work_scope("selection", Some(&[PANEL]), None);
    result(&open_scoped(session, scope, scoped_files(SELECTED_PAGE)));
}

/// Deletes `side` and adds one with the same names, lines and place.
fn recreate_side() -> Vec<Json> {
    vec![
        delete(SIDE),
        add("inside", "pages/home.dsn#home", Some("side")),
        add("inside", SIDE, Some("note")),
        set(NOTE_LINE, text("Note")),
    ]
}

/// The findings of [`recreate_side`]: the baseline `side` is removed and
/// a new one is added, although the source reads the same.
fn side_replaced() -> BTreeSet<(String, String)> {
    let note = format!("{SIDE}/note");
    changes(&[
        ("removed", SIDE),
        ("removed", &note),
        ("removed", NOTE_LINE),
        ("added", SIDE),
        ("added", &note),
        ("added", NOTE_LINE),
    ])
}

#[test]
fn authoring_scope_refuses_replacing_an_outside_subtree_with_an_identical_one() {
    let mut session = Session::new();
    open_selected(&mut session);
    let revision = session.revision().unwrap();
    let replaced = edit(&mut session, "apply", recreate_side());
    assert_eq!(replaced.get("ok"), Some(&Json::Bool(false)), "{}", replaced.to_text());
    assert_eq!(out_of_scope(&replaced), side_replaced());
    assert_eq!(session.revision().unwrap(), revision);

    let later = edit(&mut session, "apply", vec![set(NOTE_LINE, text("Changed"))]);
    assert_eq!(later.get("ok"), Some(&Json::Bool(false)), "{}", later.to_text());
    assert_eq!(out_of_scope(&later), changes(&[("changed", NOTE_LINE)]));
    assert_eq!(session.revision().unwrap(), revision);
}

#[test]
fn authoring_scope_refuses_a_whole_batch_that_replaces_an_outside_subtree() {
    let mut session = Session::new();
    open_selected(&mut session);
    let revision = session.revision().unwrap();
    let inside = set(&format!("{PANEL}/field@content.text.value"), text("Typed"));
    let mut commands = vec![inside.clone()];
    commands.extend(recreate_side());
    let refused = edit(&mut session, "apply", commands);
    assert_eq!(refused.get("ok"), Some(&Json::Bool(false)), "{}", refused.to_text());
    assert_eq!(out_of_scope(&refused), side_replaced());
    assert_eq!(session.revision().unwrap(), revision);
    let current = result(&call(&mut session, "inspect", Vec::new())).clone();
    assert!(source(&current, "pages/home.dsn").contains("\"Field\""));

    let accepted = edit(&mut session, "apply", vec![inside]);
    assert_eq!(accepted.get("ok"), Some(&Json::Bool(true)), "{}", accepted.to_text());
    assert!(source(result(&accepted), "pages/home.dsn").contains("\"Typed\""));
}

#[test]
fn authoring_selection_scope_follows_a_rename_of_its_root() {
    let mut session = Session::new();
    open_selected(&mut session);
    let renamed = edit(&mut session, "apply", vec![rename(PANEL, "box")]);
    assert_eq!(renamed.get("ok"), Some(&Json::Bool(true)), "{}", renamed.to_text());
    assert!(source(result(&renamed), "pages/home.dsn").contains("thing box"));

    let inside = edit(
        &mut session,
        "apply",
        vec![
            set("pages/home.dsn#home/box/field@content.text.value", text("Typed")),
            add("inside", "pages/home.dsn#home/box", Some("hint")),
        ],
    );
    assert_eq!(inside.get("ok"), Some(&Json::Bool(true)), "{}", inside.to_text());
    assert!(source(result(&inside), "pages/home.dsn").contains("thing hint"));

    let revision = session.revision().unwrap();
    let outside = edit(&mut session, "apply", vec![set(NOTE_LINE, text("Changed"))]);
    assert_eq!(outside.get("ok"), Some(&Json::Bool(false)), "{}", outside.to_text());
    assert_eq!(out_of_scope(&outside), changes(&[("changed", NOTE_LINE)]));
    assert_eq!(session.revision().unwrap(), revision);
}

#[test]
fn authoring_selection_scope_refuses_moving_its_root_into_an_outside_parent() {
    let mut session = Session::new();
    open_selected(&mut session);
    let child = edit(&mut session, "apply", vec![rename(&format!("{PANEL}/field"), "input")]);
    assert_eq!(child.get("ok"), Some(&Json::Bool(true)), "{}", child.to_text());
    assert!(source(result(&child), "pages/home.dsn").contains("thing input"));

    let revision = session.revision().unwrap();
    let moved = edit(&mut session, "apply", vec![move_inside(PANEL, SIDE)]);
    assert_eq!(moved.get("ok"), Some(&Json::Bool(false)), "{}", moved.to_text());
    assert_eq!(out_of_scope(&moved), changes(&[("changed", "pages/home.dsn#home"), ("changed", SIDE)]));
    assert_eq!(session.revision().unwrap(), revision);
}

const OPTIONS_PAGE: &str = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n\n  thing panel\n    thing field\n      content.text.value: \"Field\"\n\n    thing hint\n      content.text.value: \"Hint\"\n\n  // The side note.\n  thing side\n    thing note\n      content.text.value: \"Note\"\n";
const FIELD: &str = "pages/home.dsn#home/panel/field";
const NOTE: &str = "pages/home.dsn#home/side/note";

/// The labels of the choices `options` gives for `query`.
fn offered(session: &mut Session, query: Vec<(&str, Json)>) -> BTreeSet<String> {
    let response = call(session, "options", vec![("query", object(query))]);
    let Some(Json::Array(choices)) = result(&response).get("choices") else {
        panic!("no choices: {}", response.to_text())
    };
    choices.iter().map(|choice| word(choice.get("label"))).collect()
}

fn named(query: &str) -> Vec<(&str, Json)> {
    vec![("name", text(query))]
}

fn select(session: &mut Session, target: &str) {
    let command = object(vec![("op", text("select")), ("target", text(target))]);
    result(&edit(session, "apply", vec![command]));
}

#[test]
fn authoring_selection_scope_options_offer_only_in_scope_choices() {
    let mut unscoped = Session::new();
    result(&call(&mut unscoped, "open", vec![("files", object(scoped_files(OPTIONS_PAGE)))]));
    let mut scoped = Session::new();
    let scope = work_scope("selection", Some(&[PANEL]), None);
    result(&open_scoped(&mut scoped, scope, scoped_files(OPTIONS_PAGE)));
    let moving = || vec![("name", text("move-placement")), ("target", text(FIELD))];
    let (inside, outside) = (format!("after({PANEL}/hint)"), format!("inside({SIDE})"));
    let mut offered_deletes = Vec::new();
    for (session, scoped) in [(&mut unscoped, false), (&mut scoped, true)] {
        let deletes = offered(session, named("delete-target"));
        offered_deletes.push(deletes.clone());
        let renames = offered(session, named("rename-target"));
        for choices in [&deletes, &renames] {
            assert!(choices.contains(FIELD), "{choices:?}");
            assert_eq!(choices.contains(SIDE), !scoped, "{choices:?}");
            assert_eq!(choices.contains("templates/card.dsn"), !scoped, "{choices:?}");
        }
        let moves = offered(session, moving());
        assert!(moves.contains(&inside), "{moves:?}");
        assert_eq!(moves.contains(&outside), !scoped, "{moves:?}");

        select(session, NOTE);
        let targets = offered(session, named("set-target"));
        assert_eq!(targets.contains("content.text.value"), !scoped, "{targets:?}");
        let commands = offered(session, named("command"));
        assert!(commands.contains("select"), "{commands:?}");
        assert_eq!(commands.contains("set"), !scoped, "{commands:?}");

        select(session, FIELD);
        let targets = offered(session, named("set-target"));
        assert!(targets.contains("content.text.value"), "{targets:?}");
        assert!(offered(session, named("command")).contains("set"));
    }
    // One rule: the scoped choices are exactly the deletes `preview` takes.
    for target in &offered_deletes[0] {
        let previewed = edit(&mut scoped, "preview", vec![delete(target)]);
        let taken = previewed.get("ok") == Some(&Json::Bool(true));
        assert_eq!(taken, offered_deletes[1].contains(target), "{target}: {}", previewed.to_text());
    }
}

#[test]
fn authoring_new_scope_options_offer_new_work_but_no_baseline_edit() {
    let mut session = Session::new();
    result(&open_scoped(&mut session, work_scope("new", Some(&[]), None), scoped_files(OPTIONS_PAGE)));
    let kinds = offered(&mut session, named("create-kind"));
    assert!(kinds.contains("page") && kinds.contains("template"), "{kinds:?}");
    result(&edit(&mut session, "apply", vec![create("page", "landing")]));
    let placements = offered(&mut session, named("add-placement"));
    assert!(placements.contains("area(pages/landing.dsn)"), "{placements:?}");
    result(&edit(&mut session, "apply", vec![add("area", "pages/landing.dsn", Some("hero"))]));
    let placements = offered(&mut session, named("add-placement"));
    assert!(placements.contains("inside(pages/landing.dsn#hero)"), "{placements:?}");

    for baseline in ["templates/card.dsn#card/label", NOTE] {
        select(&mut session, baseline);
        let targets = offered(&mut session, named("set-target"));
        assert!(targets.is_empty(), "{baseline}: {targets:?}");
        let commands = offered(&mut session, named("command"));
        assert!(!commands.contains("set"), "{baseline}: {commands:?}");
    }
    let line = "templates/card.dsn#card/label@content.text.value";
    let values = offered(&mut session, vec![("name", text("set-value")), ("target", text(line))]);
    assert!(values.is_empty(), "{values:?}");
}

const OUTLINE_PAGE: &str = "page home\n  placements: { home: { x: 40, y: 80 }, sketch: { x: 600, y: 0 } }\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n\n  thing panel\n    thing field\n      content.text.value: \"Field\"\n\n  // The side note.\n  thing side\n    structure.spread: { appearance.fill.color: #FFFFFF }\n\nthing sketch\n  geometry.size.width: 1\n  content.text.value: 5\n";
const OUTLINE_CARD: &str = "thing card\n  structure.template: true\n  structure.parameters: { $title: text = \"Card\", $count: number }\n  structure.example: [\n    { name: plain, arguments: { title: \"A\", count: 1 } },\n    { name: busy, arguments: { count: 9 } },\n  ]\n\n  thing label\n    content.text.value: $title\n";
const COLORS: &str = "variables color: color\n  mode scheme: light | dark\n  primary\n    light: #0D99FF\n    dark: #0C8CE9\n  ink\n    light: #111111\n    dark: #EEEEEE\n";

/// A canonical package with a declaration of every kind `outline` reads,
/// one error and one warning.
fn outline_files() -> Json {
    let asset = object(vec![("base64", text(&base64::encode(&[0, 255]))), ("mime", text("image/png"))]);
    object(vec![
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(OUTLINE_PAGE)),
        ("templates/card.dsn", text(OUTLINE_CARD)),
        ("variables/color.dsn", text(COLORS)),
        ("types.dsn", text("type Draft\n  title: text\n")),
        (
            "contract.dsn",
            text(
                "type Receipt\n  id: text\n\ndata drafts(): list<text>\n\naction send(message: text): Receipt\n",
            ),
        ),
        ("assets/images/mark.png", asset),
    ])
}

#[test]
fn authoring_outline_summarizes_the_authored_lines_of_every_declaration() {
    let mut session = Session::new();
    let opened = call(&mut session, "open", vec![("files", outline_files())]);
    assert_eq!(source(result(&opened), "pages/home.dsn"), OUTLINE_PAGE, "the fixture is canonical");
    let revision = session.revision();
    let response = call(&mut session, "outline", Vec::new());
    let outline = result(&response);
    let expected = |source: &str| json::parse(source).unwrap();
    assert_eq!(
        outline.get("manifest"),
        Some(&expected(r#"{"identity":"package.dsn#manifest","package":"acme/test","entry":"home"}"#))
    );
    assert_eq!(
        outline.get("pages"),
        Some(&expected(
            r#"[{"identity":"pages/home.dsn#page:home","roots":[
                {"identity":"pages/home.dsn#home","screen":"true",
                 "size":{"geometry.size.width":"320","geometry.size.height":"240"},"placement":{"x":40,"y":80}},
                {"identity":"pages/home.dsn#sketch","screen":null,
                 "size":{"geometry.size.width":"1"},"placement":{"x":600,"y":0}}]}]"#
        ))
    );
    assert_eq!(
        outline.get("templates"),
        Some(&expected(
            r#"[{"identity":"templates/card.dsn#card","parameters":[
                {"identity":"templates/card.dsn#card@structure.parameters:$title","name":"title","type":"text","default":"\"Card\""},
                {"identity":"templates/card.dsn#card@structure.parameters:$count","name":"count","type":"number","default":null}],
                "examples":["plain","busy"]}]"#
        ))
    );
    assert_eq!(
        outline.get("collections"),
        Some(&expected(
            r#"[{"identity":"variables/color.dsn#color","type":"color",
                 "axis":{"name":"scheme","modes":["light","dark"]},
                 "metadata":{"description":null,"deprecated":null,"extensions":{}},"scope":null,"groups":[],
                 "entries":["primary","ink"]}]"#
        ))
    );
    assert_eq!(
        outline.get("types"),
        Some(&expected(
            r#"[{"identity":"contract.dsn#type:Receipt","fields":["id"],"alias":null},
                {"identity":"types.dsn#type:Draft","fields":["title"],"alias":null}]"#
        ))
    );
    assert_eq!(
        outline.get("members"),
        Some(&expected(
            r#"[{"identity":"contract.dsn#data:drafts","parameters":[],"result":"list<text>"},
                {"identity":"contract.dsn#action:send","parameters":["message"],"result":"Receipt"}]"#
        ))
    );
    assert_eq!(outline.get("assets"), Some(&texts(&["assets/images/mark.png"])));
    assert_eq!(outline.get("diagnostics"), Some(&expected(r#"{"errors":1,"warnings":1,"unsupported":0}"#)));
    assert_eq!(outline.get("truncated"), Some(&Json::Bool(false)));
    assert_eq!(session.revision(), revision);
}

/// Shared agent pipeline item 5, 02 §8.10–§8.11: `outline` lists a
/// collection's metadata, its scope and its groups with their metadata.
#[test]
fn authoring_outline_lists_a_collections_metadata_scope_and_groups() {
    let radius = "variables radius: length\n  description \"Corner radii\"\n  deprecated false\n  scope strict appearance.border.radius\n  group brand\n    description \"The brand\"\n  brand.sm: 4\n  md: 8\n";
    let mut session = Session::new();
    let files = object(vec![
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(OUTLINE_PAGE)),
        ("variables/radius.dsn", text(radius)),
    ]);
    result(&call(&mut session, "open", vec![("files", files)]));
    let response = call(&mut session, "outline", Vec::new());
    let expected = json::parse(
        r#"[{"identity":"variables/radius.dsn#radius","type":"length","axis":null,
             "metadata":{"description":"\"Corner radii\"","deprecated":"false","extensions":{}},
             "scope":{"strict":true,"paths":["appearance.border.radius"]},
             "groups":[{"path":"brand","metadata":{"description":"\"The brand\"","deprecated":null,"extensions":{}}}],
             "entries":["brand.sm","md"]}]"#,
    )
    .unwrap();
    assert_eq!(result(&response).get("collections"), Some(&expected));
}

/// 08 §8.5: the `set.value` options of a collection's scope node add each
/// schema path its type serves that the scope does not cover yet and keep
/// its strictness; a path no line of that type is under is not offered,
/// and an offered value applies.
#[test]
fn authoring_scope_options_offer_the_paths_a_collections_type_serves() {
    let radius = "variables radius: length\n  scope strict appearance.border.radius\n  sm: 4\n";
    let mut session = Session::new();
    let files = object(vec![
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(OUTLINE_PAGE)),
        ("variables/radius.dsn", text(radius)),
    ]);
    result(&call(&mut session, "open", vec![("files", files)]));
    let scope = "variables/radius.dsn#radius/scope";
    let values = offered(&mut session, vec![("name", text("set-value")), ("target", text(scope))]);
    let width = values
        .iter()
        .find(|value| value.contains("appearance.border.width"))
        .unwrap_or_else(|| panic!("no width path: {values:?}"))
        .clone();
    assert!(width.contains("appearance.border.radius") && width.contains("true"), "{width}");
    assert!(!values.iter().any(|value| value.contains("appearance.fill.color")), "{values:?}");
    assert!(!values.iter().any(|value| value.contains("appearance.border.radius.")), "{values:?}");
    result(&edit(&mut session, "apply", vec![set(scope, desen(&width))]));
}

/// One `subtree` read through the JSON Session API.
fn subtree(session: &mut Session, target: &str) -> Json {
    let response = call(session, "subtree", vec![("target", text(target))]);
    result(&response).clone()
}

/// The `subtree` answer for `identity`: its canonical lines and the
/// identities inside them.
fn read(identity: &str, source: &str, lines: &[(&str, &str)]) -> Json {
    object(vec![
        ("identity", text(identity)),
        ("text", text(source)),
        ("lines", Json::Object(lines.iter().map(|(node, at)| (node.to_string(), text(at))).collect())),
        ("truncated", Json::Bool(false)),
    ])
}

/// Opens `files` with the test manifest; each is written canonically.
fn open_canonical(session: &mut Session, files: &[(&str, &str)]) {
    let mut all = vec![("package.dsn", text(MANIFEST))];
    all.extend(files.iter().map(|(path, written)| (*path, text(written))));
    let opened = call(session, "open", vec![("files", object(all))]);
    for (path, written) in files {
        assert_eq!(source(result(&opened), path), *written, "{path} is canonical");
    }
}

#[test]
fn authoring_subtree_returns_exactly_one_nodes_canonical_lines() {
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", outline_files())]));
    let field = "pages/home.dsn#home/panel/field";
    assert_eq!(
        subtree(&mut session, PANEL),
        read(
            PANEL,
            "  thing panel\n    thing field\n      content.text.value: \"Field\"\n",
            &[
                (PANEL, "pages/home.dsn:9"),
                (field, "pages/home.dsn:10"),
                ("pages/home.dsn#home/panel/field@content.text.value", "pages/home.dsn:11"),
            ],
        )
    );
    assert_eq!(
        subtree(&mut session, SIDE),
        read(
            SIDE,
            "  // The side note.\n  thing side\n    structure.spread: { appearance.fill.color: #FFFFFF }\n",
            &[
                (SIDE, "pages/home.dsn:14"),
                ("pages/home.dsn#home/side@structure.spread", "pages/home.dsn:15")
            ],
        )
    );
    let primary = "variables/color.dsn#color/entry:primary";
    assert_eq!(
        subtree(&mut session, primary),
        read(
            primary,
            "  primary\n    light: #0D99FF\n    dark: #0C8CE9\n",
            &[
                (primary, "variables/color.dsn:3"),
                ("variables/color.dsn#color/entry:primary/mode:light", "variables/color.dsn:4"),
                ("variables/color.dsn#color/entry:primary/mode:dark", "variables/color.dsn:5"),
            ],
        )
    );
    let example = "templates/card.dsn#card@structure.example";
    assert_eq!(
        subtree(&mut session, example),
        read(
            example,
            "  structure.example: [\n    { name: plain, arguments: { title: \"A\", count: 1 } },\n    { name: busy, arguments: { count: 9 } },\n  ]\n",
            &[(example, "templates/card.dsn:4")],
        )
    );
    assert_eq!(
        subtree(&mut session, "types.dsn"),
        read(
            "types.dsn",
            "type Draft\n  title: text\n",
            &[
                ("types.dsn#file", "types.dsn:1"),
                ("types.dsn#type:Draft", "types.dsn:1"),
                ("types.dsn#type:Draft/field:title", "types.dsn:2"),
            ],
        )
    );
    let revision = session.revision();
    for unknown in ["pages/home.dsn#home/missing", "assets/images/mark.png", "home"] {
        let response = call(&mut session, "subtree", vec![("target", text(unknown))]);
        assert_eq!(code(&response), "unknown-identity", "{unknown}");
    }
    assert_eq!(session.revision(), revision);
}

/// Two broken declarations whose last entries stand right above their
/// member's closing line: a one-line value, then a broken one.
const DECLARED: &str = "page home\n\nthing home\n  state.local: {\n    $a = 1,\n    $b = 2,\n    $c = 3,\n    $d = 4,\n    $e = 5,\n  }\n\n  // the title\n  thing title\n    content.text.value: \"x\"\n\nthing form\n  state.local: {\n    $a = 1,\n    $e = {\n      a: 1,\n      b: 2,\n      c: 3,\n      d: 4,\n      e: 5,\n    },\n  }\n  structure.screen: true\n";

/// A declaration entry's text ends where its own lines end, not at its
/// member's closing line (08 §6.3 gives where a node starts only).
#[test]
fn authoring_subtree_ends_the_last_entry_of_a_broken_declaration_at_its_own_lines() {
    let mut session = Session::new();
    open_canonical(&mut session, &[("pages/home.dsn", DECLARED)]);
    let last = "pages/home.dsn#home@state.local:$e";
    assert_eq!(subtree(&mut session, last), read(last, "    $e = 5,\n", &[(last, "pages/home.dsn:9")]));
    let broken = "pages/home.dsn#form@state.local:$e";
    assert_eq!(
        subtree(&mut session, broken),
        read(
            broken,
            "    $e = {\n      a: 1,\n      b: 2,\n      c: 3,\n      d: 4,\n      e: 5,\n    },\n",
            &[(broken, "pages/home.dsn:19")],
        )
    );
    let member = "pages/home.dsn#form@state.local";
    assert_eq!(
        subtree(&mut session, member),
        read(
            member,
            "  state.local: {\n    $a = 1,\n    $e = {\n      a: 1,\n      b: 2,\n      c: 3,\n      d: 4,\n      e: 5,\n    },\n  }\n",
            &[
                (member, "pages/home.dsn:17"),
                ("pages/home.dsn#form@state.local:$a", "pages/home.dsn:18"),
                (broken, "pages/home.dsn:19"),
            ],
        )
    );
}

/// Broken placements, whose last entry stands above the block's closing
/// line, and one-line placements whose entries share the commented line.
const PLACED: &str = "page work\n  // Authoring positions.\n  placements: {\n    a: { x: 1, y: 2 },\n    b: { x: 3, y: 4 },\n    c: { x: 5, y: 6 },\n    d: { x: 7, y: 8 },\n    e: { x: 9, y: 10 },\n  }\n\nthing a\n\nthing b\n\nthing c\n\nthing d\n\nthing e\n";
const PAIRED: &str = "page pair\n  // Two positions.\n  placements: { f: { x: 1, y: 2 }, g: { x: 3, y: 4 } }\n\nthing f\n\nthing g\n";

#[test]
fn authoring_subtree_reads_a_page_placement_without_its_block_or_the_next_node() {
    let mut session = Session::new();
    open_canonical(&mut session, &[("pages/work.dsn", PLACED), ("pages/pair.dsn", PAIRED)]);
    let last = "pages/work.dsn#page:work@placements:e";
    assert_eq!(
        subtree(&mut session, last),
        read(last, "    e: { x: 9, y: 10 },\n", &[(last, "pages/work.dsn:8")])
    );
    let shared = "pages/pair.dsn#page:pair@placements:g";
    assert_eq!(
        subtree(&mut session, shared),
        read(
            shared,
            "  placements: { f: { x: 1, y: 2 }, g: { x: 3, y: 4 } }\n",
            &[(shared, "pages/pair.dsn:3")]
        )
    );
    let block = "pages/work.dsn#page:work@placements";
    let placements = "  // Authoring positions.\n  placements: {\n    a: { x: 1, y: 2 },\n    b: { x: 3, y: 4 },\n    c: { x: 5, y: 6 },\n    d: { x: 7, y: 8 },\n    e: { x: 9, y: 10 },\n  }\n";
    let page = "pages/work.dsn#page:work";
    let mut inside = vec![(page.to_string(), "pages/work.dsn:1".to_string())];
    inside.push((block.to_string(), "pages/work.dsn:3".to_string()));
    inside.extend(
        ["a", "b", "c", "d", "e"]
            .iter()
            .zip(4..)
            .map(|(name, line)| (format!("{block}:{name}"), format!("pages/work.dsn:{line}"))),
    );
    let inside: Vec<(&str, &str)> = inside.iter().map(|(node, at)| (node.as_str(), at.as_str())).collect();
    assert_eq!(subtree(&mut session, block), read(block, placements, inside.get(1..).unwrap()));
    assert_eq!(subtree(&mut session, page), read(page, &format!("page work\n{placements}"), &inside));
}

/// A broken member line followed by the next one's comment and line, and a
/// one-line declaration whose entry shares its commented member line.
const LINED_CARD: &str = "thing card\n  structure.template: true\n  structure.parameters: {\n    $a: number,\n    $b: number,\n    $c: number,\n    $d: number,\n    $e: number,\n  }\n  // Two examples.\n  structure.example: [{ name: plain }, { name: busy }]\n\n  thing label\n    content.text.value: \"Label\"\n    // Its own count.\n    state.local: { $n = 1 }\n";

#[test]
fn authoring_subtree_reads_member_lines_and_the_entries_on_them_exactly() {
    let mut session = Session::new();
    open_canonical(&mut session, &[("templates/card.dsn", LINED_CARD)]);
    let parameters = "templates/card.dsn#card@structure.parameters";
    let mut inside = vec![(parameters.to_string(), "templates/card.dsn:3".to_string())];
    inside.extend(
        ["a", "b", "c", "d", "e"]
            .iter()
            .zip(4..)
            .map(|(name, line)| (format!("{parameters}:${name}"), format!("templates/card.dsn:{line}"))),
    );
    let inside: Vec<(&str, &str)> = inside.iter().map(|(node, at)| (node.as_str(), at.as_str())).collect();
    assert_eq!(
        subtree(&mut session, parameters),
        read(
            parameters,
            "  structure.parameters: {\n    $a: number,\n    $b: number,\n    $c: number,\n    $d: number,\n    $e: number,\n  }\n",
            &inside,
        )
    );
    let example = "templates/card.dsn#card@structure.example";
    assert_eq!(
        subtree(&mut session, example),
        read(
            example,
            "  // Two examples.\n  structure.example: [{ name: plain }, { name: busy }]\n",
            &[(example, "templates/card.dsn:11")],
        )
    );
    let count = "templates/card.dsn#card/label@state.local:$n";
    assert_eq!(
        subtree(&mut session, count),
        read(count, "    state.local: { $n = 1 }\n", &[(count, "templates/card.dsn:16")])
    );
    let local = "templates/card.dsn#card/label@state.local";
    assert_eq!(
        subtree(&mut session, local),
        read(
            local,
            "    // Its own count.\n    state.local: { $n = 1 }\n",
            &[(local, "templates/card.dsn:16"), (count, "templates/card.dsn:16")],
        )
    );
}

/// A type whose last field stands above its `end` comment, a key and an
/// alias on their types' commented lines, and contract results on a
/// commented member line and on a broken one's closing line.
const LINED_TYPES: &str = "// Drafts the designer keeps.\ntype Draft key id\n  id: text\n  title: text\n  // More fields later.\n\n// Sizes.\ntype Size = sm | md | lg\n";
const LINED_CONTRACT: &str = "type Receipt\n  id: text\n\n// Lists the drafts.\ndata drafts(): list<text>\n\naction send(\n  a: text,\n  b: text,\n  c: text,\n  d: text,\n  e: text,\n): Receipt\n  // Sent once.\n";

#[test]
fn authoring_subtree_reads_type_fields_and_declaration_members_exactly() {
    let mut session = Session::new();
    open_canonical(&mut session, &[("types.dsn", LINED_TYPES), ("contract.dsn", LINED_CONTRACT)]);
    let title = "types.dsn#type:Draft/field:title";
    assert_eq!(subtree(&mut session, title), read(title, "  title: text\n", &[(title, "types.dsn:4")]));
    let draft = "types.dsn#type:Draft";
    let key = "types.dsn#type:Draft/key";
    assert_eq!(
        subtree(&mut session, draft),
        read(
            draft,
            "// Drafts the designer keeps.\ntype Draft key id\n  id: text\n  title: text\n  // More fields later.\n",
            &[
                (draft, "types.dsn:2"),
                (key, "types.dsn:2"),
                ("types.dsn#type:Draft/field:id", "types.dsn:3"),
                (title, "types.dsn:4"),
            ],
        )
    );
    assert_eq!(subtree(&mut session, key), read(key, "type Draft key id\n", &[(key, "types.dsn:2")]));
    let alias = "types.dsn#type:Size/alias";
    assert_eq!(
        subtree(&mut session, alias),
        read(alias, "type Size = sm | md | lg\n", &[(alias, "types.dsn:8")])
    );
    let drafts = "contract.dsn#data:drafts/result";
    assert_eq!(
        subtree(&mut session, drafts),
        read(drafts, "data drafts(): list<text>\n", &[(drafts, "contract.dsn:5")])
    );
    let result = "contract.dsn#action:send/result";
    assert_eq!(subtree(&mut session, result), read(result, "): Receipt\n", &[(result, "contract.dsn:13")]));
    let send = "contract.dsn#action:send";
    let mut inside = vec![(send.to_string(), "contract.dsn:7".to_string())];
    inside.extend(
        ["a", "b", "c", "d", "e"]
            .iter()
            .zip(8..)
            .map(|(name, line)| (format!("{send}/param:{name}"), format!("contract.dsn:{line}"))),
    );
    inside.push((result.to_string(), "contract.dsn:13".to_string()));
    let inside: Vec<(&str, &str)> = inside.iter().map(|(node, at)| (node.as_str(), at.as_str())).collect();
    assert_eq!(
        subtree(&mut session, send),
        read(
            send,
            "action send(\n  a: text,\n  b: text,\n  c: text,\n  d: text,\n  e: text,\n): Receipt\n  // Sent once.\n",
            &inside,
        )
    );
}

/// The `changes` result, after the checkpoint `after` when one is given.
fn journal(session: &mut Session, after: Option<f64>) -> Json {
    let fields = after.map(|after| vec![("after", Json::Number(after))]).unwrap_or_default();
    let response = call(session, "changes", fields);
    assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "changes: {}", response.to_text());
    response.get("result").unwrap().clone()
}

fn checkpoints(changes: &Json) -> &[Json] {
    match changes.get("checkpoints") {
        Some(Json::Array(checkpoints)) => checkpoints,
        _ => panic!("no checkpoints: {}", changes.to_text()),
    }
}

fn pending(changes: &Json) -> &Json {
    changes.get("pending").unwrap_or_else(|| panic!("no pending: {}", changes.to_text()))
}

fn list<'a>(value: &'a Json, field: &str) -> &'a [Json] {
    match value.get(field) {
        Some(Json::Array(items)) => items,
        _ => panic!("no `{field}` list: {}", value.to_text()),
    }
}

/// The `field` of each item, as texts.
fn fields_of(items: &[Json], field: &str) -> Vec<String> {
    items.iter().map(|item| word(item.get(field))).collect()
}

/// A file's stamp in a change: its SHA-256 and byte length.
fn stamp(source: &str) -> Json {
    object(vec![
        ("sha256", text(&to_hex(&sha256(source.as_bytes())))),
        ("bytes", Json::Number(source.len() as f64)),
    ])
}

/// Applies `change`'s commands with its page and selection as one atomic
/// transaction, and returns the snapshot.
fn replay(session: &mut Session, change: &Json) -> Json {
    let revision = session.revision().unwrap();
    let response = call(
        session,
        "apply",
        vec![
            ("expected_revision", text(&revision)),
            ("commands", change.get("commands").unwrap().clone()),
            ("page", change.get("page").unwrap().clone()),
            ("selection", change.get("selection").unwrap().clone()),
        ],
    );
    result(&response).clone()
}

fn home_files(page: &str) -> Json {
    object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(page))])
}

#[test]
fn authoring_changes_close_one_verified_checkpoint_per_valid_apply() {
    let mut session = Session::new();
    let opened = result(&call(&mut session, "open", vec![("files", home_files(PAGE))])).clone();
    let empty = journal(&mut session, None);
    assert_eq!(empty.get("sequence"), Some(&Json::Number(0.0)));
    assert!(checkpoints(&empty).is_empty());
    let first =
        edit(&mut session, "apply", vec![set("pages/home.dsn#home/title@content.text.value", text("First"))]);
    let first = result(&first).clone();
    let second = edit(
        &mut session,
        "apply",
        vec![
            add("inside", "pages/home.dsn#home", Some("subtitle")),
            set("pages/home.dsn#home/subtitle@content.text.value", text("Second")),
        ],
    );
    let second = result(&second).clone();

    let all = journal(&mut session, None);
    let closed = checkpoints(&all);
    assert_eq!(closed.len(), 2, "{}", all.to_text());
    assert_eq!(all.get("sequence"), Some(&Json::Number(2.0)));
    for (checkpoint, sequence) in closed.iter().zip([1.0, 2.0]) {
        assert_eq!(checkpoint.get("sequence"), Some(&Json::Number(sequence)));
        assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(1.0)));
        let review = checkpoint.get("review").unwrap();
        assert_eq!(review.get("blocking"), Some(&Json::Bool(false)), "{}", review.to_text());
    }
    assert_eq!(pending(&all).get("transactions"), Some(&Json::Number(0.0)));
    let later = journal(&mut session, Some(1.0));
    assert_eq!(checkpoints(&later), &closed[1..]);
    assert!(checkpoints(&journal(&mut session, Some(2.0))).is_empty());

    let page = |snapshot: &Json| source(snapshot, "pages/home.dsn");
    let changed = |before: &Json, after: &Json| {
        Json::Array(vec![object(vec![
            ("path", text("pages/home.dsn")),
            ("before", stamp(&page(before))),
            ("after", stamp(&page(after))),
        ])])
    };
    assert_eq!(closed[0].get("files"), Some(&changed(&opened, &first)));
    assert_eq!(closed[1].get("files"), Some(&changed(&first, &second)));
    assert!(list(&closed[0], "added").is_empty(), "{}", closed[0].to_text());
    // The commands start in the page and selection of the document before.
    assert_eq!(closed[0].get("page"), opened.get("page"));
    assert_eq!(closed[1].get("selection"), first.get("selection"));
    let added: Vec<String> = list(&closed[1], "added").iter().map(|identity| word(Some(identity))).collect();
    assert!(added.contains(&"pages/home.dsn#home/subtitle".to_string()), "{added:?}");
    assert!(list(&closed[1], "removed").is_empty(), "{}", closed[1].to_text());

    // Each checkpoint, replayed by the general `run-commands` from the one
    // before it, gives the accepted files.
    let mut replayed = Session::new();
    result(&call(&mut replayed, "open", vec![("files", home_files(PAGE))]));
    for (checkpoint, accepted) in closed.iter().zip([&first, &second]) {
        let snapshot = replay(&mut replayed, checkpoint);
        assert_eq!(snapshot.get("files"), accepted.get("files"));
    }
}

#[test]
fn authoring_changes_keep_a_review_blocked_apply_pending_until_a_later_apply_resolves_it() {
    let form = "pages/home.dsn#home/form";
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", home_files(PAGE))]));
    let mut commands = vec![add("inside", "pages/home.dsn#home", Some("form"))];
    for (field, label) in [("email", "Email"), ("password", "Password")] {
        commands.push(add("inside", form, Some(field)));
        commands.push(add("inside", &format!("{form}/{field}"), Some("caption")));
        commands.push(set(&format!("{form}/{field}/caption@content.text.value"), text(label)));
    }
    result(&edit(&mut session, "apply", commands));
    let blocked = journal(&mut session, None);
    assert!(checkpoints(&blocked).is_empty(), "{}", blocked.to_text());
    let waiting = pending(&blocked);
    assert_eq!(waiting.get("transactions"), Some(&Json::Number(1.0)));
    assert_eq!(fields_of(list(waiting, "blocking"), "code"), ["repeated-structure"]);
    assert!(list(waiting, "errors").is_empty(), "{}", waiting.to_text());

    let field = "templates/field.dsn#field";
    let mut commands = vec![
        create("template", "field"),
        set(&format!("{field}@structure.parameters"), object(vec![("$desen", text("{ $label: text }"))])),
        add("inside", field, Some("caption")),
        set(&format!("{field}/caption@content.text.value"), object(vec![("$desen", text("$label"))])),
    ];
    for (name, label) in [("email", "Email"), ("password", "Password")] {
        commands.push(delete(&format!("{form}/{name}/caption")));
        commands
            .push(set(&format!("{form}/{name}@structure.instance"), object(vec![("$desen", text("field"))])));
        commands.push(set(&format!("{form}/{name}@label"), text(label)));
    }
    let resolved = result(&edit(&mut session, "apply", commands)).clone();
    let closed = journal(&mut session, None);
    let [checkpoint] = checkpoints(&closed) else { panic!("one checkpoint: {}", closed.to_text()) };
    assert_eq!(checkpoint.get("sequence"), Some(&Json::Number(1.0)));
    assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(2.0)));
    let after = pending(&closed);
    assert_eq!(after.get("transactions"), Some(&Json::Number(0.0)));
    assert!(list(after, "blocking").is_empty(), "{}", after.to_text());
    let added: Vec<String> = list(checkpoint, "added").iter().map(|identity| word(Some(identity))).collect();
    for node in [field.to_string(), format!("{form}/email"), format!("{form}/password")] {
        assert!(added.contains(&node), "{node}: {added:?}");
    }
    assert!(
        !added.iter().any(|identity| identity.starts_with(&format!("{form}/email/caption"))),
        "{added:?}"
    );
    assert_eq!(fields_of(list(checkpoint, "files"), "path"), ["pages/home.dsn", "templates/field.dsn"]);
    assert_eq!(list(checkpoint, "files")[1].get("before"), Some(&Json::Null));

    let mut replayed = Session::new();
    result(&call(&mut replayed, "open", vec![("files", home_files(PAGE))]));
    assert_eq!(replay(&mut replayed, checkpoint).get("files"), resolved.get("files"));
}

#[test]
fn authoring_changes_keep_a_new_error_outside_the_written_nodes_pending() {
    let field = "pages/home.dsn#home/panel/field";
    let relation = "pages/home.dsn#home/caption@accessibility.relations.labelled-by";
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", home_files(SCOPED_PAGE))]));
    // The editor accepts the delete: no node it wrote has a new error. The
    // caption's relation, which it did not write, now names nothing.
    result(&edit(&mut session, "apply", vec![delete(field)]));
    let checked = result(&call(&mut session, "check", Vec::new())).clone();
    assert_eq!(checked.get("valid"), Some(&Json::Bool(false)), "{}", checked.to_text());
    let broken = journal(&mut session, None);
    assert!(checkpoints(&broken).is_empty(), "{}", broken.to_text());
    let waiting = pending(&broken);
    assert_eq!(waiting.get("transactions"), Some(&Json::Number(1.0)));
    assert!(list(waiting, "blocking").is_empty(), "{}", waiting.to_text());
    let errors = list(waiting, "errors");
    assert_eq!(fields_of(errors, "code"), ["D1007"]);
    assert_eq!(fields_of(errors, "identity"), [relation]);

    let repaired = edit(&mut session, "apply", vec![set(relation, object(vec![("$desen", text("@panel"))]))]);
    let repaired = result(&repaired).clone();
    let closed = journal(&mut session, None);
    let [checkpoint] = checkpoints(&closed) else { panic!("one checkpoint: {}", closed.to_text()) };
    assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(2.0)));
    assert!(list(pending(&closed), "errors").is_empty(), "{}", closed.to_text());
    let removed: Vec<String> =
        list(checkpoint, "removed").iter().map(|identity| word(Some(identity))).collect();
    assert!(removed.contains(&field.to_string()), "{removed:?}");
    let changed: Vec<String> =
        list(checkpoint, "changed").iter().map(|identity| word(Some(identity))).collect();
    assert_eq!(changed, [relation]);

    let mut replayed = Session::new();
    result(&call(&mut replayed, "open", vec![("files", home_files(SCOPED_PAGE))]));
    assert_eq!(replay(&mut replayed, checkpoint).get("files"), repaired.get("files"));
}

#[test]
fn authoring_changes_restart_at_open_and_journal_only_accepted_scoped_transactions() {
    let title = "pages/home.dsn#home/title@content.text.value";
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", home_files(PAGE))]));
    result(&edit(&mut session, "apply", vec![set(title, text("Before"))]));
    assert_eq!(checkpoints(&journal(&mut session, None)).len(), 1);
    let revision = session.revision().unwrap();
    let reopened =
        call(&mut session, "open", vec![("files", home_files(PAGE)), ("expected_revision", text(&revision))]);
    result(&reopened);
    let restarted = journal(&mut session, None);
    assert_eq!(restarted.get("sequence"), Some(&Json::Number(0.0)));
    assert!(checkpoints(&restarted).is_empty(), "{}", restarted.to_text());
    assert_eq!(pending(&restarted).get("transactions"), Some(&Json::Number(0.0)));
    assert_eq!(
        code(&call(&mut session, "changes", vec![("after", Json::Number(1.0))])),
        "unknown-checkpoint"
    );
    result(&edit(&mut session, "apply", vec![set(title, text("After"))]));
    let again = journal(&mut session, Some(0.0));
    let [checkpoint] = checkpoints(&again) else { panic!("one checkpoint: {}", again.to_text()) };
    assert_eq!(checkpoint.get("sequence"), Some(&Json::Number(1.0)));
    assert!(!checkpoint.to_text().contains("Before"), "{}", checkpoint.to_text());

    let mut scoped = Session::new();
    result(&open_scoped(&mut scoped, work_scope("new", Some(&[]), None), scoped_files(PAGE)));
    result(&edit(&mut scoped, "apply", vec![create("page", "landing")]));
    let outside = "templates/card.dsn#card/label@content.text.value";
    let refused = edit(&mut scoped, "apply", vec![set(outside, text("Changed"))]);
    assert_eq!(out_of_scope(&refused), changes(&[("changed", outside)]));
    result(&edit(
        &mut scoped,
        "apply",
        vec![
            add("area", "pages/landing.dsn", Some("hero")),
            set("pages/landing.dsn#hero@geometry.size.width", Json::Number(390.0)),
            add("inside", "pages/landing.dsn#hero", Some("headline")),
            set("pages/landing.dsn#hero/headline@content.text.value", text("Welcome")),
        ],
    ));
    let made = journal(&mut scoped, None);
    let closed = checkpoints(&made);
    assert_eq!(closed.len(), 2, "{}", made.to_text());
    assert_eq!(pending(&made).get("transactions"), Some(&Json::Number(0.0)));
    for checkpoint in closed {
        assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(1.0)));
        assert!(!checkpoint.to_text().contains("templates/card.dsn"), "{}", checkpoint.to_text());
    }
    assert_eq!(fields_of(list(&closed[0], "files"), "path"), ["pages/landing.dsn"]);
}

#[test]
fn authoring_change_set_composes_every_checkpoint_from_the_opened_document() {
    let mut session = Session::new();
    let opened = result(&call(&mut session, "open", vec![("files", home_files(PAGE))])).clone();
    result(&edit(
        &mut session,
        "apply",
        vec![set("pages/home.dsn#home/title@content.text.value", text("First"))],
    ));
    let second = edit(
        &mut session,
        "apply",
        vec![
            add("inside", "pages/home.dsn#home", Some("subtitle")),
            set("pages/home.dsn#home/subtitle@content.text.value", text("Second")),
        ],
    );
    let second = result(&second).clone();
    // A hole is an unfinished value: the editor keeps it as a draft, and
    // the whole package's check makes it an error.
    let hole = object(vec![("$desen", text("?"))]);
    result(&edit(&mut session, "apply", vec![set("pages/home.dsn#home/subtitle@content.text.value", hole)]));
    let journaled = journal(&mut session, None);
    let closed = checkpoints(&journaled);
    assert_eq!(closed.len(), 2, "{}", journaled.to_text());
    assert_eq!(fields_of(list(pending(&journaled), "errors"), "code"), ["D6203"]);

    let set_of = result(&call(&mut session, "change-set", Vec::new())).clone();
    assert_eq!(set_of.get("sequence"), Some(&Json::Number(2.0)));
    assert_eq!(set_of.get("transactions"), Some(&Json::Number(2.0)));
    let composed: Vec<Json> =
        closed.iter().flat_map(|checkpoint| list(checkpoint, "commands").to_vec()).collect();
    assert_eq!(list(&set_of, "commands"), composed.as_slice());
    assert_eq!(set_of.get("page"), opened.get("page"));
    let files = Json::Array(vec![object(vec![
        ("path", text("pages/home.dsn")),
        ("before", stamp(&source(&opened, "pages/home.dsn"))),
        ("after", stamp(&source(&second, "pages/home.dsn"))),
    ])]);
    assert_eq!(set_of.get("files"), Some(&files));

    // The change set reaches the last checkpoint, not the pending hole.
    let mut replayed = Session::new();
    result(&call(&mut replayed, "open", vec![("files", home_files(PAGE))]));
    assert_eq!(replay(&mut replayed, &set_of).get("files"), second.get("files"));
}

/// Why the pending transactions are not closed: a refusal or null.
fn refusal(changes: &Json) -> &Json {
    pending(changes).get("refusal").unwrap_or_else(|| panic!("no refusal: {}", changes.to_text()))
}

/// `SCOPED_PAGE` whose caption names a thing the page does not have.
fn dangling_page() -> String {
    SCOPED_PAGE.replace("@field", "@gone")
}

const CAPTION_RELATION: &str = "pages/home.dsn#home/caption@accessibility.relations.labelled-by";

#[test]
fn authoring_changes_close_no_checkpoint_while_an_opened_error_remains() {
    let page = dangling_page();
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", home_files(&page))]));
    let checked = result(&call(&mut session, "check", Vec::new())).clone();
    assert_eq!(checked.get("runnable"), Some(&Json::Bool(false)), "{}", checked.to_text());
    assert_eq!(fields_of(list(&checked, "diagnostics"), "code"), ["D1007"]);

    // The editor previews and accepts an edit beside the error the opened
    // document has: no node it writes has a new error (08 §8.4, §11).
    let unrelated = vec![set("pages/home.dsn#home/panel/field@content.text.value", text("Changed"))];
    let previewed = edit(&mut session, "preview", unrelated.clone());
    assert!(result(&previewed).get("proposal").is_some(), "{}", previewed.to_text());
    let accepted = result(&edit(&mut session, "apply", unrelated)).clone();
    assert!(source(&accepted, "pages/home.dsn").contains("\"Changed\""));
    let waiting = journal(&mut session, None);
    assert!(checkpoints(&waiting).is_empty(), "{}", waiting.to_text());
    assert_eq!(pending(&waiting).get("transactions"), Some(&Json::Number(1.0)));
    // The error is not new, yet the whole package does not run.
    assert!(list(pending(&waiting), "errors").is_empty(), "{}", waiting.to_text());
    let why = refusal(&waiting);
    assert_eq!(why.get("code"), Some(&text("not-runnable")), "{}", waiting.to_text());
    assert_eq!(fields_of(list(why, "diagnostics"), "code"), ["D1007"]);
    assert_eq!(fields_of(list(why, "diagnostics"), "identity"), [CAPTION_RELATION]);

    let repaired =
        edit(&mut session, "apply", vec![set(CAPTION_RELATION, object(vec![("$desen", text("@field"))]))]);
    let repaired = result(&repaired).clone();
    let closed = journal(&mut session, None);
    let [checkpoint] = checkpoints(&closed) else { panic!("one checkpoint: {}", closed.to_text()) };
    assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(2.0)));
    assert_eq!(refusal(&closed), &Json::Null);
    let changed: Vec<String> =
        list(checkpoint, "changed").iter().map(|identity| word(Some(identity))).collect();
    assert!(changed.contains(&CAPTION_RELATION.to_string()), "{changed:?}");

    let mut replayed = Session::new();
    result(&call(&mut replayed, "open", vec![("files", home_files(&page))]));
    assert_eq!(replay(&mut replayed, checkpoint).get("files"), repaired.get("files"));
}

#[test]
fn authoring_changes_close_no_checkpoint_while_an_opened_unsupported_use_remains() {
    let unsupported = "pages/home.dsn#home@content.text.value";
    let page = "page home\nthing home\n  state.local: { $value = \"a\" }\n  content.text.value: \"{upper($value)}\"\n  structure.screen: true\n";
    let files = object(vec![
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(page)),
        ("contract.dsn", text("data messages(): list<text>\n")),
    ]);
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", files.clone())]));
    let checked = result(&call(&mut session, "check", Vec::new())).clone();
    assert_eq!(checked.get("valid"), Some(&Json::Bool(true)), "{}", checked.to_text());
    assert_eq!(checked.get("runnable"), Some(&Json::Bool(false)), "{}", checked.to_text());

    let unrelated = vec![set("pages/home.dsn#home@geometry.size.width", Json::Number(320.0))];
    result(&edit(&mut session, "preview", unrelated.clone()));
    result(&edit(&mut session, "apply", unrelated));
    let waiting = journal(&mut session, None);
    assert!(checkpoints(&waiting).is_empty(), "{}", waiting.to_text());
    assert!(list(pending(&waiting), "unsupported").is_empty(), "{}", waiting.to_text());
    let why = refusal(&waiting);
    assert_eq!(why.get("code"), Some(&text("not-runnable")), "{}", waiting.to_text());
    assert_eq!(fields_of(list(why, "diagnostics"), "code"), ["R7403"]);
    assert_eq!(fields_of(list(why, "diagnostics"), "identity"), [unsupported]);

    let remove = object(vec![("op", text("remove")), ("target", text(unsupported))]);
    let removed = result(&edit(&mut session, "apply", vec![remove])).clone();
    let checked = result(&call(&mut session, "check", Vec::new())).clone();
    assert_eq!(checked.get("runnable"), Some(&Json::Bool(true)), "{}", checked.to_text());
    let closed = journal(&mut session, None);
    let [checkpoint] = checkpoints(&closed) else { panic!("one checkpoint: {}", closed.to_text()) };
    assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(2.0)));
    assert_eq!(refusal(&closed), &Json::Null);
    let gone: Vec<String> = list(checkpoint, "removed").iter().map(|identity| word(Some(identity))).collect();
    assert!(gone.contains(&unsupported.to_string()), "{gone:?}");

    let mut replayed = Session::new();
    result(&call(&mut replayed, "open", vec![("files", files)]));
    assert_eq!(replay(&mut replayed, checkpoint).get("files"), removed.get("files"));
}

#[test]
fn authoring_change_set_refuses_while_its_end_is_not_runnable() {
    let page = dangling_page();
    let mut session = Session::new();
    let opened = result(&call(&mut session, "open", vec![("files", home_files(&page))])).clone();
    for edits in
        [Vec::new(), vec![set("pages/home.dsn#home/panel/field@content.text.value", text("Changed"))]]
    {
        if !edits.is_empty() {
            result(&edit(&mut session, "apply", edits));
        }
        let refused = call(&mut session, "change-set", Vec::new());
        assert_eq!(refused.get("ok"), Some(&Json::Bool(false)), "{}", refused.to_text());
        let error = refused.get("error").unwrap();
        assert_eq!(error.get("code"), Some(&text("not-runnable")), "{}", refused.to_text());
        assert_eq!(fields_of(list(error, "diagnostics"), "identity"), [CAPTION_RELATION]);
    }

    let repaired =
        edit(&mut session, "apply", vec![set(CAPTION_RELATION, object(vec![("$desen", text("@field"))]))]);
    let repaired = result(&repaired).clone();
    let set_of = result(&call(&mut session, "change-set", Vec::new())).clone();
    assert_eq!(set_of.get("sequence"), Some(&Json::Number(1.0)));
    assert_eq!(set_of.get("transactions"), Some(&Json::Number(2.0)));
    assert_eq!(set_of.get("page"), opened.get("page"));
    let mut replayed = Session::new();
    result(&call(&mut replayed, "open", vec![("files", home_files(&page))]));
    assert_eq!(replay(&mut replayed, &set_of).get("files"), repaired.get("files"));
}

#[test]
fn authoring_offered_methods_are_what_capabilities_lists_and_the_rest_is_refused() {
    let without_open: Vec<&str> = METHODS.iter().copied().filter(|method| *method != "open").collect();
    let methods = Methods::excluding(&["open"]).unwrap();
    assert_eq!(methods.names(), without_open.as_slice());
    assert!(!methods.offers("open") && methods.offers("capabilities") && methods.offers("apply"));
    assert_eq!(Methods::all().names(), METHODS);
    assert_eq!(Methods::default(), Methods::all());
    for excluded in [&["opne"][..], &["capabilities"], &["open", "open"]] {
        let error = Methods::excluding(excluded).unwrap_err();
        assert!(error.contains(&format!("`{}`", excluded[0])), "{error}");
    }

    // Before a document: the refusal comes before the method runs.
    let mut fresh = Session::new();
    fresh.offer(methods.clone());
    let files = || ("files", home_files(PAGE));
    let refused = call(&mut fresh, "open", vec![files()]);
    assert_eq!(code(&refused), "method-not-offered");
    assert_eq!(refused.get("revision"), Some(&Json::Null));
    assert!(fresh.document().is_none());

    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let opened = result(&call(&mut session, "inspect", Vec::new())).clone();
    session.offer(methods.clone());
    let listed = result(&call(&mut session, "capabilities", Vec::new())).clone();
    assert_eq!(
        listed.get("methods"),
        Some(&Json::Array(without_open.iter().map(|method| text(method)).collect()))
    );
    for fields in [vec![files()], vec![files(), ("expected_revision", text("1"))]] {
        let refused = call(&mut session, "open", fields);
        assert_eq!(code(&refused), "method-not-offered", "{}", refused.to_text());
        assert!(refused.to_text().contains("`open`"), "{}", refused.to_text());
        assert_eq!(refused.get("revision"), Some(&text("1")));
    }
    assert_eq!(result(&call(&mut session, "inspect", Vec::new())), &opened);
    // A method the protocol does not have, and a malformed request, are
    // refused as before.
    assert_eq!(code(&call(&mut session, "unknown", Vec::new())), "unsupported-method");
    assert_eq!(code(&call(&mut session, "open", vec![("extra", Json::Null)])), "invalid-request");
    let accepted = edit(
        &mut session,
        "apply",
        vec![set("pages/home.dsn#home/title@content.text.value", text("Offered"))],
    );
    assert_eq!(result(&accepted).get("scope"), Some(&Json::Null));
    assert_eq!(accepted.get("revision"), Some(&text("2")));
}

#[test]
fn authoring_change_set_files_are_the_end_document_its_record_stamps() {
    let missing = Session::new().change_set_files().unwrap_err();
    assert_eq!(missing.get("code"), Some(&text("no-document")));

    let mut session = Session::new();
    let opened = result(&call(&mut session, "open", vec![("files", home_files(PAGE))])).clone();
    let first =
        edit(&mut session, "apply", vec![set("pages/home.dsn#home/title@content.text.value", text("First"))]);
    let first = result(&first).clone();
    // An unnamed add stays pending: review blocks it.
    result(&edit(&mut session, "apply", vec![add("inside", "pages/home.dsn#home", None)]));
    let saved = session.change_set_files().unwrap();
    assert_eq!(&saved.record, result(&call(&mut session, "change-set", Vec::new())));
    assert_eq!(saved.record.get("sequence"), Some(&Json::Number(1.0)));
    assert_eq!(saved.pending, 1);

    // The files are the last checkpoint's document, not the pending one.
    let Some(Json::Object(end)) = first.get("files") else { panic!("no files: {}", first.to_text()) };
    let paths: Vec<&String> = end.iter().map(|(path, _)| path).collect();
    assert_eq!(saved.files.keys().collect::<Vec<_>>(), paths);
    for (path, content) in end {
        let Json::String(source) = content else { panic!("{path} is not text") };
        assert_eq!(saved.files.get(path).map(Vec::as_slice), Some(source.as_bytes()), "{path}");
    }
    assert_ne!(source(&opened, "pages/home.dsn"), source(&first, "pages/home.dsn"));
    for change in list(&saved.record, "files") {
        let path = word(change.get("path"));
        let bytes = &saved.files[&path];
        let stamp = object(vec![
            ("sha256", text(&to_hex(&sha256(bytes)))),
            ("bytes", Json::Number(bytes.len() as f64)),
        ]);
        assert_eq!(change.get("after"), Some(&stamp), "{path}");
    }

    // It refuses as `change-set` does.
    let mut broken = Session::new();
    result(&call(&mut broken, "open", vec![("files", home_files(&dangling_page()))]));
    let refused = broken.change_set_files().unwrap_err();
    assert_eq!(refused.get("code"), Some(&text("not-runnable")), "{}", refused.to_text());
    assert_eq!(Some(&refused), call(&mut broken, "change-set", Vec::new()).get("error"));
}

/// A text of this many characters: four checkpoints that each hold one
/// fit the change journal's budget, one request's bytes, and five do not.
const LARGE_TEXT: usize = MAX_REQUEST_BYTES * 2 / 9;

/// The pages one large text is spread over: with a sixteenth of it, each
/// page's file stays within a `.dsn` file's 1 MiB (02 §2 item 6), so that
/// every checkpoint's end opens again.
const LARGE_PAGES: usize = 16;

/// `home_files(PAGE)` with the pages `part0` to `part15`, each a thing
/// with a title.
fn large_files() -> Json {
    let mut files =
        vec![("package.dsn".to_string(), text(MANIFEST)), ("pages/home.dsn".to_string(), text(PAGE))];
    for index in 0..LARGE_PAGES {
        let page = format!(
            "page part{index}\nthing part{index}\n  geometry.size.width: 320\n  geometry.size.height: 240\n\n  thing title\n    content.text.value: \"Original\"\n"
        );
        files.push((format!("pages/part{index}.dsn"), text(&page)));
    }
    Json::Object(files)
}

/// Sets the title of every page of `large_files` to its share of a large
/// text of `letter`s.
fn large_titles(letter: &str) -> Vec<Json> {
    let share = letter.repeat(LARGE_TEXT / LARGE_PAGES);
    (0..LARGE_PAGES)
        .map(|index| {
            set(&format!("pages/part{index}.dsn#part{index}/title@content.text.value"), text(&share))
        })
        .collect()
}

/// The `code` of a refusal, or none when the request was accepted; it
/// never prints a response, which holds the large text.
fn refused_code(response: &Json) -> Option<&Json> {
    response.get("error").and_then(|error| error.get("code"))
}

/// Nothing is accepted that the change journal cannot hold: an apply, or
/// the token of a preview, that would pass its budget is refused before
/// acceptance. The document, its revision and every closed checkpoint stay
/// as they were, and the change set still delivers those checkpoints.
#[test]
fn authoring_apply_past_the_change_journal_budget_is_refused_before_acceptance() {
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", large_files())]));
    for letter in ["a", "b", "c", "d"] {
        let accepted = edit(&mut session, "apply", large_titles(letter));
        assert_eq!(refused_code(&accepted), None, "{letter}");
    }
    let before = journal(&mut session, None);
    assert_eq!(checkpoints(&before).len(), 4);
    let revision = session.revision().unwrap();
    let accepted = result(&call(&mut session, "inspect", Vec::new())).clone();

    let past = large_titles("e");
    let refused = edit(&mut session, "apply", past.clone());
    assert_eq!(refused_code(&refused), Some(&text("journal-full")));
    let message = word(refused.get("error").and_then(|error| error.get("message")));
    assert!(message.contains("save"), "{message}");
    assert_eq!(session.revision().unwrap(), revision);
    assert!(result(&call(&mut session, "inspect", Vec::new())) == &accepted, "the document changed");
    assert!(journal(&mut session, None) == before, "the journal changed");

    // A preview accepts nothing, so it is made; its token is refused alike.
    let previewed = edit(&mut session, "preview", past);
    let token = result(&previewed).get("proposal").unwrap().clone();
    let applied =
        call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", token)]);
    assert_eq!(refused_code(&applied), Some(&text("journal-full")));
    assert_eq!(session.revision().unwrap(), revision);

    // The closed checkpoints stay deliverable.
    let set_of = result(&call(&mut session, "change-set", Vec::new())).clone();
    assert_eq!(set_of.get("sequence"), Some(&Json::Number(4.0)));
    assert_eq!(set_of.get("transactions"), Some(&Json::Number(4.0)));
}

/// The `code` of an `error` object a Rust host receives.
fn error_code(error: &Json) -> String {
    word(error.get("code"))
}

/// `Session::acknowledge` refuses a sequence the session holds no
/// checkpoint of and one already acknowledged, without a change. It drops
/// the checkpoints up to its sequence, also some of them, keeps the later
/// ones with their sequences, and the change set then composes from the
/// acknowledged checkpoint's end; later checkpoints keep counting.
#[test]
fn authoring_acknowledge_moves_the_journals_base_and_refuses_other_sequences() {
    let title = "pages/home.dsn#home/title@content.text.value";
    assert_eq!(error_code(&Session::new().acknowledge(1).unwrap_err()), "no-document");

    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", home_files(PAGE))]));
    for sequence in [0, 1] {
        assert_eq!(error_code(&session.acknowledge(sequence).unwrap_err()), "unknown-checkpoint");
    }
    let first = result(&edit(&mut session, "apply", vec![set(title, text("First"))])).clone();
    let second = result(&edit(&mut session, "apply", vec![set(title, text("Second"))])).clone();
    let both = journal(&mut session, None);
    assert_eq!(both.get("acknowledged"), Some(&Json::Number(0.0)));
    let closed = checkpoints(&both).to_vec();
    assert_eq!(closed.len(), 2, "{}", both.to_text());
    let revision = session.revision();
    assert_eq!(error_code(&session.acknowledge(3).unwrap_err()), "unknown-checkpoint");
    assert_eq!(journal(&mut session, None), both);

    session.acknowledge(1).unwrap();
    assert_eq!(session.revision(), revision);
    let after = journal(&mut session, None);
    assert_eq!(after.get("acknowledged"), Some(&Json::Number(1.0)));
    assert_eq!(after.get("sequence"), Some(&Json::Number(2.0)));
    assert_eq!(checkpoints(&after), &closed[1..]);
    let earlier = call(&mut session, "changes", vec![("after", Json::Number(0.0))]);
    assert_eq!(code(&earlier), "acknowledged-checkpoint");
    assert_eq!(checkpoints(&journal(&mut session, Some(1.0))), &closed[1..]);
    assert_eq!(error_code(&session.acknowledge(0).unwrap_err()), "unknown-checkpoint");
    assert_eq!(error_code(&session.acknowledge(1).unwrap_err()), "acknowledged-checkpoint");
    assert_eq!(journal(&mut session, None), after);

    // The change set composes the later checkpoint from the first's end.
    let set_of = result(&call(&mut session, "change-set", Vec::new())).clone();
    assert_eq!(set_of.get("sequence"), Some(&Json::Number(2.0)));
    assert_eq!(set_of.get("transactions"), Some(&Json::Number(1.0)));
    assert_eq!(list(&set_of, "commands"), list(&closed[1], "commands"));
    let files = Json::Array(vec![object(vec![
        ("path", text("pages/home.dsn")),
        ("before", stamp(&source(&first, "pages/home.dsn"))),
        ("after", stamp(&source(&second, "pages/home.dsn"))),
    ])]);
    assert_eq!(set_of.get("files"), Some(&files));
    let mut replayed = Session::new();
    result(&call(&mut replayed, "open", vec![("files", first.get("files").unwrap().clone())]));
    assert_eq!(replay(&mut replayed, &set_of).get("files"), second.get("files"));

    // Acknowledging the last checkpoint leaves none to compose.
    session.acknowledge(2).unwrap();
    let empty = result(&call(&mut session, "change-set", Vec::new())).clone();
    assert_eq!(empty.get("sequence"), Some(&Json::Number(2.0)));
    assert_eq!(empty.get("transactions"), Some(&Json::Number(0.0)));
    assert!(list(&empty, "commands").is_empty() && list(&empty, "files").is_empty(), "{}", empty.to_text());
    result(&edit(&mut session, "apply", vec![set(title, text("Third"))]));
    let next = journal(&mut session, None);
    let [checkpoint] = checkpoints(&next) else { panic!("one checkpoint: {}", next.to_text()) };
    assert_eq!(checkpoint.get("sequence"), Some(&Json::Number(3.0)));
    assert_eq!(list(checkpoint, "files")[0].get("before"), Some(&stamp(&source(&second, "pages/home.dsn"))));
}

/// Acknowledging changes neither the accepted document nor what waits:
/// the pending tail keeps its transactions and why they wait, the review
/// answers the same, and once repaired the tail closes into the next
/// checkpoint, which replays from the acknowledged end. An unnamed add
/// pending across an acknowledgement still blocks.
#[test]
fn authoring_acknowledge_keeps_the_accepted_document_and_the_pending_tail() {
    let subtitle = "pages/home.dsn#home/subtitle@content.text.value";
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", home_files(PAGE))]));
    let commands = vec![add("inside", "pages/home.dsn#home", Some("subtitle")), set(subtitle, text("First"))];
    let first = result(&edit(&mut session, "apply", commands)).clone();
    result(&edit(&mut session, "apply", vec![set(subtitle, object(vec![("$desen", text("?"))]))]));
    let inspected = result(&call(&mut session, "inspect", Vec::new())).clone();
    let review = reviewed(&mut session);
    let revision = session.revision();
    let waiting = pending(&journal(&mut session, None)).clone();
    assert_eq!(waiting.get("transactions"), Some(&Json::Number(1.0)), "{}", waiting.to_text());
    assert_eq!(fields_of(list(&waiting, "errors"), "code"), ["D6203"]);

    session.acknowledge(1).unwrap();
    assert_eq!(session.revision(), revision);
    assert_eq!(result(&call(&mut session, "inspect", Vec::new())), &inspected);
    assert_eq!(reviewed(&mut session), review);
    assert_eq!(pending(&journal(&mut session, None)), &waiting);
    let held = result(&call(&mut session, "change-set", Vec::new())).clone();
    assert_eq!(held.get("sequence"), Some(&Json::Number(1.0)));
    assert!(list(&held, "files").is_empty(), "{}", held.to_text());

    let repaired = result(&edit(&mut session, "apply", vec![set(subtitle, text("Repaired"))])).clone();
    let closed = journal(&mut session, None);
    let [checkpoint] = checkpoints(&closed) else { panic!("one checkpoint: {}", closed.to_text()) };
    assert_eq!(checkpoint.get("sequence"), Some(&Json::Number(2.0)));
    assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(2.0)));
    let mut replayed = Session::new();
    result(&call(&mut replayed, "open", vec![("files", first.get("files").unwrap().clone())]));
    assert_eq!(replay(&mut replayed, checkpoint).get("files"), repaired.get("files"));

    result(&edit(&mut session, "apply", vec![add("inside", "pages/home.dsn#home", None)]));
    assert_eq!(codes(&reviewed(&mut session)), ["unnamed-add"]);
    session.acknowledge(2).unwrap();
    assert_eq!(codes(&reviewed(&mut session)), ["unnamed-add"]);
    assert_eq!(fields_of(list(pending(&journal(&mut session, None)), "blocking"), "code"), ["unnamed-add"]);
}

/// The work scope's ownership and roots come from the session's
/// provenance, not from the journal: after any number of
/// acknowledgements, new work still edits the page it made and not a
/// baseline template, and a selection still follows its renamed root and
/// refuses what is outside it.
#[test]
fn authoring_acknowledge_keeps_the_owned_nodes_and_the_followed_roots_of_the_work_scope() {
    let mut session = Session::new();
    result(&open_scoped(&mut session, work_scope("new", Some(&[]), None), scoped_files(PAGE)));
    result(&edit(&mut session, "apply", vec![create("page", "landing")]));
    session.acknowledge(1).unwrap();
    let width = |value: f64| set("pages/landing.dsn#hero@geometry.size.width", Json::Number(value));
    let hero = vec![add("area", "pages/landing.dsn", Some("hero")), width(390.0)];
    let owned = edit(&mut session, "apply", hero);
    assert!(source(result(&owned), "pages/landing.dsn").contains("thing hero"));
    session.acknowledge(2).unwrap();
    let again = edit(&mut session, "apply", vec![width(400.0)]);
    assert!(source(result(&again), "pages/landing.dsn").contains("geometry.size.width: 400"));
    session.acknowledge(3).unwrap();
    let line = "templates/card.dsn#card/label@content.text.value";
    let refused = edit(&mut session, "apply", vec![set(line, text("Changed"))]);
    assert_eq!(out_of_scope(&refused), changes(&[("changed", line)]));

    let mut selected = Session::new();
    open_selected(&mut selected);
    result(&edit(&mut selected, "apply", vec![rename(PANEL, "box")]));
    selected.acknowledge(1).unwrap();
    let typed = set("pages/home.dsn#home/box/field@content.text.value", text("Typed"));
    assert!(
        source(result(&edit(&mut selected, "apply", vec![typed])), "pages/home.dsn").contains("\"Typed\"")
    );
    selected.acknowledge(2).unwrap();
    let hint = edit(&mut selected, "apply", vec![add("inside", "pages/home.dsn#home/box", Some("hint"))]);
    assert!(source(result(&hint), "pages/home.dsn").contains("thing hint"));
    let outside = edit(&mut selected, "apply", vec![set(NOTE_LINE, text("Changed"))]);
    assert_eq!(out_of_scope(&outside), changes(&[("changed", NOTE_LINE)]));
    let journaled = journal(&mut selected, None);
    assert_eq!(journaled.get("acknowledged"), Some(&Json::Number(2.0)));
    assert_eq!(journaled.get("sequence"), Some(&Json::Number(3.0)));
}

/// What a host acknowledges leaves the budget: the apply the journal
/// refused is accepted once part of the journal is acknowledged, and the
/// change set composes the checkpoints after it from its end. Replayed
/// from a fresh open of that end, the change set gives the accepted
/// document, whose files open again.
#[test]
fn authoring_acknowledge_frees_the_budget_its_checkpoints_held() {
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", large_files())]));
    let mut ends = Vec::new();
    for letter in ["a", "b", "c", "d"] {
        let accepted = edit(&mut session, "apply", large_titles(letter));
        assert_eq!(refused_code(&accepted), None, "{letter}");
        ends.push(accepted);
    }
    let past = large_titles("e");
    assert_eq!(refused_code(&edit(&mut session, "apply", past.clone())), Some(&text("journal-full")));

    // Acknowledging the first two of the four replays them from the opened
    // document to make the second's end the base.
    session.acknowledge(2).unwrap();
    let accepted = edit(&mut session, "apply", past);
    assert_eq!(refused_code(&accepted), None);
    let held = journal(&mut session, None);
    assert_eq!(held.get("acknowledged"), Some(&Json::Number(2.0)));
    let sequences: Vec<&Json> =
        checkpoints(&held).iter().filter_map(|checkpoint| checkpoint.get("sequence")).collect();
    assert_eq!(sequences, [&Json::Number(3.0), &Json::Number(4.0), &Json::Number(5.0)]);
    let set_of = result(&call(&mut session, "change-set", Vec::new())).clone();
    assert_eq!(set_of.get("sequence"), Some(&Json::Number(5.0)));
    assert_eq!(set_of.get("transactions"), Some(&Json::Number(3.0)));
    let changed = list(&set_of, "files");
    assert_eq!(changed.len(), LARGE_PAGES);
    for change in changed {
        let path = word(change.get("path"));
        assert_eq!(change.get("after"), Some(&stamp(&source(result(&accepted), &path))), "{path}");
        assert_eq!(change.get("before"), Some(&stamp(&source(result(&ends[1]), &path))), "{path}");
    }
    let mut replayed = Session::new();
    result(&call(&mut replayed, "open", vec![("files", result(&ends[1]).get("files").unwrap().clone())]));
    let end = replay(&mut replayed, &set_of);
    assert!(
        end.get("files") == result(&accepted).get("files"),
        "the change set does not give the accepted document"
    );
    let mut reopened = Session::new();
    let opened =
        call(&mut reopened, "open", vec![("files", result(&accepted).get("files").unwrap().clone())]);
    assert!(
        result(&opened).get("files") == result(&accepted).get("files"),
        "the accepted document opens otherwise"
    );
}

/// A checkpoint's files open again: an accepted edit whose page passes a
/// `.dsn` file's size limit (02 §2 item 6) closes no checkpoint, so no
/// change set holds it and a host has nothing of it to save; the pending
/// refusal carries the reader's D6008. An edit that brings the page back
/// within the limit closes both into one checkpoint, whose end opens.
#[test]
fn authoring_changes_close_no_checkpoint_whose_files_a_fresh_open_refuses() {
    let title = "pages/home.dsn#home/title@content.text.value";
    let mut session = Session::new();
    let opened = result(&call(&mut session, "open", vec![("files", home_files(PAGE))])).clone();
    let oversized = edit(&mut session, "apply", vec![set(title, text(&"x".repeat(1 << 20)))]);
    assert_eq!(refused_code(&oversized), None);
    let waiting = journal(&mut session, None);
    assert_eq!(checkpoints(&waiting).len(), 0, "a checkpoint closed over a file a fresh open refuses");
    assert_eq!(pending(&waiting).get("transactions"), Some(&Json::Number(1.0)));
    let why = refusal(&waiting);
    assert_eq!(why.get("code"), Some(&text("not-openable")), "{}", why.to_text());
    assert_eq!(fields_of(list(why, "diagnostics"), "code"), ["D6008"]);
    assert_eq!(fields_of(list(why, "diagnostics"), "file"), ["pages/home.dsn"]);
    let held = result(&call(&mut session, "change-set", Vec::new())).clone();
    assert_eq!(held.get("sequence"), Some(&Json::Number(0.0)));
    let saved = session.change_set_files().unwrap();
    assert_eq!(saved.pending, 1);
    let home = saved.files.get("pages/home.dsn").map(Vec::as_slice);
    assert!(
        home == Some(source(&opened, "pages/home.dsn").as_bytes()),
        "the change set holds the oversized page"
    );

    let fits = result(&edit(&mut session, "apply", vec![set(title, text("Fits"))])).clone();
    let closed = journal(&mut session, None);
    assert_eq!(checkpoints(&closed).len(), 1);
    assert_eq!(checkpoints(&closed)[0].get("transactions"), Some(&Json::Number(2.0)));
    assert_eq!(refusal(&closed), &Json::Null);
    let mut reopened = Session::new();
    let end = call(&mut reopened, "open", vec![("files", fits.get("files").unwrap().clone())]);
    assert_eq!(result(&end).get("files"), fits.get("files"));
}

/// The `message` of a refusal; it never prints a response, which may hold
/// a large text.
fn refused_message(response: &Json) -> String {
    word(response.get("error").and_then(|error| error.get("message")))
}

/// A pending tail is measured as the record it would close into, with its
/// commands encoded as the API encodes them: a control character is one
/// byte in memory and six encoded (`\\u{1}` in a JSON string). A page past
/// its 1 MiB waits, so each such apply joins the tail; the one that would
/// make the record larger than a checkpoint can hold is refused before it
/// is accepted, without the advice to save, since no checkpoint is held.
/// The tail it left still closes once repaired: nothing stops for good.
#[test]
fn authoring_an_escaped_pending_tail_is_refused_before_it_could_never_close() {
    let title = "pages/home.dsn#home/title@content.text.value";
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", home_files(PAGE))]));
    let escaped = "\u{1}".repeat(MAX_REQUEST_BYTES / 28);
    for attempt in 0..4 {
        let accepted = edit(&mut session, "apply", vec![set(title, text(&escaped))]);
        assert_eq!(refused_code(&accepted), None, "apply {attempt}");
    }
    let waiting = journal(&mut session, None);
    assert_eq!(pending(&waiting).get("transactions"), Some(&Json::Number(4.0)));
    assert_eq!(refusal(&waiting).get("code"), Some(&text("not-openable")));
    let revision = session.revision().unwrap();

    let refused = edit(&mut session, "apply", vec![set(title, text(&escaped))]);
    assert_eq!(refused_code(&refused), Some(&text("journal-full")));
    let message = refused_message(&refused);
    assert!(!message.to_lowercase().contains("save"), "{message}");
    assert_eq!(session.revision().unwrap(), revision);

    let repaired = edit(&mut session, "apply", vec![set(title, text("Fixed"))]);
    assert_eq!(refused_code(&repaired), None);
    let closed = journal(&mut session, None);
    let [checkpoint] = checkpoints(&closed) else { panic!("no single checkpoint closed") };
    assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(5.0)));
    assert_eq!(refusal(&closed), &Json::Null);
}

/// The journal reads a checkpoint's commands back as the API reads them.
/// A text within a text's code points whose source form passes them has
/// an encoding the API's own reader refuses, so the transaction is refused
/// before it is accepted: it never joins a tail no repair could close, and
/// the next edit closes a checkpoint.
#[test]
fn authoring_a_transaction_whose_encoding_does_not_read_back_is_refused_before_acceptance() {
    let title = "pages/home.dsn#home/title@content.text.value";
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", home_files(PAGE))]));
    let revision = session.revision().unwrap();
    let long = "x".repeat(crate::eval::limits::TEXT_CODE_POINTS - 1);
    let refused = edit(&mut session, "apply", vec![set(title, text(&long))]);
    assert_eq!(refused_code(&refused), Some(&text("journal-full")));
    assert_eq!(session.revision().unwrap(), revision);

    let repaired = edit(&mut session, "apply", vec![set(title, text("Repaired"))]);
    assert_eq!(refused_code(&repaired), None);
    let closed = journal(&mut session, None);
    assert_eq!(checkpoints(&closed).len(), 1);
    assert_eq!(checkpoints(&closed)[0].get("transactions"), Some(&Json::Number(1.0)));
}

/// A session opened with a work scope opens no other, so `journal-full`
/// never tells it to reopen: its checkpoints leave the journal once a host
/// saves and acknowledges them, and a session no host saves continues in
/// a new session from its change set and accepted document.
#[test]
fn authoring_journal_full_never_advises_a_reopen_the_scope_lock_refuses() {
    let mut session = Session::new();
    let scope = work_scope("existing", None, None);
    result(&call(&mut session, "open", vec![("files", large_files()), ("scope", scope)]));
    for letter in ["a", "b", "c", "d"] {
        let accepted = edit(&mut session, "apply", large_titles(letter));
        assert_eq!(refused_code(&accepted), None, "{letter}");
    }
    let revision = session.revision().unwrap();
    let refused = edit(&mut session, "apply", large_titles("e"));
    assert_eq!(refused_code(&refused), Some(&text("journal-full")));
    let message = refused_message(&refused);
    assert!(!message.contains("reopen"), "{message}");
    assert!(message.contains("save") && message.contains("new session"), "{message}");
    let reopened =
        call(&mut session, "open", vec![("files", large_files()), ("expected_revision", text(&revision))]);
    assert_eq!(code(&reopened), "scope-locked");
}

/// An unnamed `add`, `create` or `rename` names a node with the engine's
/// name. A later accepted `rename` with a name whose target is that node,
/// at its identity now, gives it one: the finding is gone and the pending
/// tail closes. Deleting the node leaves nothing unnamed either. A named
/// rename of another node changes nothing. No name text is read: the node
/// is the one the add selects, the page the create opens, the identity the
/// rename moved its target to.
#[test]
fn authoring_a_named_rename_of_the_node_an_unnamed_record_named_clears_its_finding() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let added =
        result(&edit(&mut session, "apply", vec![add("inside", "pages/home.dsn#home", None)])).clone();
    let made = word(added.get("selection"));
    assert_eq!(codes(&reviewed(&mut session)), ["unnamed-add"]);
    result(&edit(&mut session, "apply", vec![rename("pages/home.dsn#home/title", "heading")]));
    assert_eq!(codes(&reviewed(&mut session)), ["unnamed-add"]);
    result(&edit(&mut session, "apply", vec![rename(&made, "subtitle")]));
    let review = reviewed(&mut session);
    assert!(codes(&review).is_empty(), "{}", review.to_text());
    let closed = journal(&mut session, None);
    let [checkpoint] = checkpoints(&closed) else { panic!("one checkpoint: {}", closed.to_text()) };
    assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(3.0)));

    // An unnamed rename: the node at the identity it moved its target to.
    let heading = "pages/home.dsn#home/heading";
    let select = object(vec![("op", text("select")), ("target", text(heading))]);
    let nameless = object(vec![("op", text("rename")), ("target", text(heading))]);
    let renamed = result(&edit(&mut session, "apply", vec![select, nameless])).clone();
    let moved = word(renamed.get("selection"));
    assert_eq!(codes(&reviewed(&mut session)), ["unnamed-add"]);
    result(&edit(&mut session, "apply", vec![rename(&moved, "caption")]));
    assert!(codes(&reviewed(&mut session)).is_empty());
    assert_eq!(checkpoints(&journal(&mut session, None)).len(), 2);

    // An unnamed create: the page it opens.
    let page = object(vec![("op", text("create")), ("kind", text("page"))]);
    let created = result(&edit(&mut session, "apply", vec![page])).clone();
    let opened = word(created.get("page"));
    assert_eq!(codes(&reviewed(&mut session)), ["unnamed-add"]);
    result(&edit(&mut session, "apply", vec![rename(&opened, "landing")]));
    assert!(codes(&reviewed(&mut session)).is_empty());
    assert_eq!(checkpoints(&journal(&mut session, None)).len(), 3);

    // A deleted node takes no name.
    let added =
        result(&edit(&mut session, "apply", vec![add("inside", "pages/home.dsn#home", None)])).clone();
    let made = word(added.get("selection"));
    assert_eq!(codes(&reviewed(&mut session)), ["unnamed-add"]);
    result(&edit(&mut session, "apply", vec![delete(&made)]));
    assert!(codes(&reviewed(&mut session)).is_empty());
}

/// A contract type before the member that uses it, then an `add` without
/// a name: the type alone is an error (D4001), but the atomic transaction
/// of all three is valid, for only its final candidate is checked (08
/// §8.4 item 6). Opened, the session refuses the type alone; the
/// transaction is accepted and its unnamed add blocks, also across an
/// unrelated named rename. Returns the node the add selected.
fn accept_an_unnamed_add_beside_a_step_invalid_alone(session: &mut Session) -> String {
    result(&open(session, Vec::new()));
    let alone = edit(session, "apply", vec![create("contract-type", "Receipt")]);
    assert_eq!(code(&alone), "command-refused", "{}", alone.to_text());
    assert!(alone.to_text().contains("D4001"), "{}", alone.to_text());
    let member = object(vec![
        ("op", text("create")),
        ("kind", text("action-member")),
        ("name", text("send")),
        ("type", object(vec![("$type", text("Receipt"))])),
    ]);
    let commands =
        vec![create("contract-type", "Receipt"), member, add("inside", "pages/home.dsn#home", None)];
    let accepted = result(&edit(session, "apply", commands)).clone();
    assert!(source(&accepted, "contract.dsn").contains("action send(): Receipt"), "{}", accepted.to_text());
    let made = word(accepted.get("selection"));
    assert_eq!(codes(&reviewed(session)), ["unnamed-add"]);
    result(&edit(session, "apply", vec![rename("pages/home.dsn#home/title", "heading")]));
    assert_eq!(codes(&reviewed(session)), ["unnamed-add"]);
    let waiting = journal(session, None);
    assert!(checkpoints(&waiting).is_empty(), "{}", waiting.to_text());
    assert_eq!(fields_of(list(pending(&waiting), "blocking"), "code"), ["unnamed-add"]);
    made
}

/// The review follows an accepted atomic transaction by the trace of the
/// run that accepted it, under the same validation boundary: a step that
/// is invalid alone does not make what its unnamed add named unknown. A
/// named rename of that node clears the finding, and the pending tail
/// closes into one checkpoint that replays to the accepted document.
#[test]
fn authoring_a_named_rename_clears_an_unnamed_add_of_a_batch_whose_step_is_invalid_alone() {
    let mut session = Session::new();
    let made = accept_an_unnamed_add_beside_a_step_invalid_alone(&mut session);
    let renamed = result(&edit(&mut session, "apply", vec![rename(&made, "subtitle")])).clone();
    let review = reviewed(&mut session);
    assert!(codes(&review).is_empty(), "{}", review.to_text());
    let closed = journal(&mut session, None);
    let [checkpoint] = checkpoints(&closed) else { panic!("one checkpoint: {}", closed.to_text()) };
    assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(3.0)), "{}", closed.to_text());
    assert!(source(&renamed, "pages/home.dsn").contains("thing subtitle"), "{}", renamed.to_text());
    let mut replayed = Session::new();
    result(&open(&mut replayed, Vec::new()));
    assert_eq!(replay(&mut replayed, checkpoint).get("files"), renamed.get("files"));
}

/// Deleting the node such an unnamed add named leaves nothing with the
/// engine's name: the finding is gone and the pending tail closes.
#[test]
fn authoring_deleting_the_node_of_an_unnamed_add_of_a_batch_whose_step_is_invalid_alone_clears_it() {
    let mut session = Session::new();
    let made = accept_an_unnamed_add_beside_a_step_invalid_alone(&mut session);
    let deleted = result(&edit(&mut session, "apply", vec![delete(&made)])).clone();
    let review = reviewed(&mut session);
    assert!(codes(&review).is_empty(), "{}", review.to_text());
    let closed = journal(&mut session, None);
    let [checkpoint] = checkpoints(&closed) else { panic!("one checkpoint: {}", closed.to_text()) };
    assert_eq!(checkpoint.get("transactions"), Some(&Json::Number(3.0)), "{}", closed.to_text());
    assert!(source(&deleted, "contract.dsn").contains("action send(): Receipt"), "{}", deleted.to_text());
}

// ---- Token collections, scope, strict sets and policy (02 §8, 04 §1.2) ----

const STRICT_RADIUS: &str =
    "variables radius: length\n  scope strict appearance.border.radius\n  sm: 4\n  md: 8\n";
const SPACE_TOKENS: &str = "variables space: length\n  2: 2\n  4: 4\n";
const TOKEN_PAGE: &str = "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  appearance.border.radius: var(radius.sm)\n\n  thing c\n    structure.instance: card\n    gap: var(space.2)\n";
const TOKEN_CARD: &str = "thing card\n  structure.template: true\n  structure.parameters: { $gap: var(space), $pad: length range \"0..64\" = 8 }\n  layout.distribution.gap: $gap\n  layout.distribution.padding: $pad\n";

fn token_files(radius: &str) -> Vec<(&'static str, Json)> {
    vec![
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(TOKEN_PAGE)),
        ("templates/card.dsn", text(TOKEN_CARD)),
        ("variables/radius.dsn", text(radius)),
        ("variables/space.dsn", text(SPACE_TOKENS)),
    ]
}

fn desen(source: &str) -> Json {
    object(vec![("$desen", text(source))])
}

fn remove(target: &str) -> Json {
    object(vec![("op", text("remove")), ("target", text(target))])
}

fn values_at(session: &mut Session, target: &str) -> BTreeSet<String> {
    offered(session, vec![("name", text("set-value")), ("target", text(target))])
}

/// The `(change, identity)` pairs of a `policy-weakened` refusal.
fn weakened(response: &Json) -> BTreeSet<(String, String)> {
    assert_eq!(code(response), "policy-weakened", "{}", response.to_text());
    let Some(Json::Array(findings)) = response.get("error").unwrap().get("diagnostics") else {
        panic!("no findings: {}", response.to_text())
    };
    findings
        .iter()
        .map(|finding| {
            assert_eq!(finding.get("code"), Some(&text("policy-weakened")), "{}", finding.to_text());
            assert!(matches!(finding.get("reason"), Some(Json::String(reason)) if !reason.is_empty()));
            (word(finding.get("change")), word(finding.get("identity")))
        })
        .collect()
}

/// 02 §8.10, schema/00 §15.1 item 3: on a line a strict collection covers
/// only its tokens are valid, so the options are its tokens and no free
/// literal input, and a literal is refused like any invalid value.
#[test]
fn authoring_a_strict_collection_line_offers_and_takes_only_its_tokens() {
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", object(token_files(STRICT_RADIUS)))]));
    let line = "pages/home.dsn#home@appearance.border.radius";
    // The line's own value is not a choice; the other strict token is.
    let values = values_at(&mut session, line);
    assert!(values.contains("var(radius.md)"), "{values:?}");
    assert!(!values.contains("var(space.2)"), "{values:?}");
    assert!(!values.iter().any(|label| label.starts_with('<')), "{values:?}");
    let refused = edit(&mut session, "apply", vec![set(line, Json::Number(6.0))]);
    assert_eq!(code(&refused), "command-refused", "{}", refused.to_text());
    result(&edit(&mut session, "apply", vec![set(line, desen("var(radius.md)"))]));
}

/// 05 §3: a `var(c)` parameter offers only the tokens of `c` for its
/// argument and refuses a literal one.
#[test]
fn authoring_a_collection_typed_parameter_offers_only_its_collections_tokens() {
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", object(token_files(STRICT_RADIUS)))]));
    let argument = "pages/home.dsn#home/c@gap";
    // The argument's own value is not a choice; the other token is.
    let values = values_at(&mut session, argument);
    assert!(values.contains("var(space.4)"), "{values:?}");
    assert!(!values.contains("var(radius.sm)"), "{values:?}");
    assert!(!values.iter().any(|label| label.starts_with('<')), "{values:?}");
    let refused = edit(&mut session, "apply", vec![set(argument, Json::Number(12.0))]);
    assert_eq!(code(&refused), "command-refused", "{}", refused.to_text());
    result(&edit(&mut session, "apply", vec![set(argument, desen("var(space.4)"))]));
}

/// Shared agent pipeline item 5: in every mode with a work scope, an edit
/// that weakens the baseline's token policy is `policy-weakened`: removing
/// `strict` or the scope, narrowing what it covers, deleting a used entry
/// or the collection, loosening a parameter range. The same edits on a
/// collection the session made are free, and a session without a work
/// scope is not judged.
#[test]
fn authoring_policy_weakening_edits_are_refused_in_an_agent_session_but_owned_ones_are_free() {
    let scope = "variables/radius.dsn#radius/scope";
    let mut session = Session::new();
    result(&open_scoped(&mut session, work_scope("existing", None, None), token_files(STRICT_RADIUS)));
    let revision = session.revision().unwrap();
    for (command, change, identity) in [
        (set(scope, desen("{ strict: false, paths: [appearance.border.radius] }")), "changed", scope),
        (remove(scope), "removed", scope),
        (
            set(scope, desen("{ strict: true, paths: [appearance.border.radius.top-start] }")),
            "changed",
            scope,
        ),
        (delete("variables/radius.dsn#radius/entry:sm"), "removed", "variables/radius.dsn#radius/entry:sm"),
        (delete("variables/radius.dsn#radius"), "removed", "variables/radius.dsn#radius"),
    ] {
        let refused = edit(&mut session, "apply", vec![command.clone()]);
        assert_eq!(weakened(&refused), changes(&[(change, identity)]), "{}", command.to_text());
        assert_eq!(session.revision().unwrap(), revision);
    }
    let parameters = "templates/card.dsn#card@structure.parameters";
    let loosened = edit(
        &mut session,
        "apply",
        vec![set(parameters, desen("{ $gap: var(space), $pad: length range \"0..100\" = 8 }"))],
    );
    assert!(weakened(&loosened).iter().all(|(_, identity)| identity.starts_with(parameters)));
    let limit = edit(
        &mut session,
        "apply",
        vec![set(parameters, desen("{ $gap: length, $pad: length range \"0..64\" = 8 }"))],
    );
    assert!(!weakened(&limit).is_empty());
    for command in [
        delete("variables/radius.dsn#radius/entry:md"),
        set(scope, desen("{ strict: true, paths: [appearance.border.radius, appearance.border.width] }")),
        set(parameters, desen("{ $gap: var(space), $pad: length range \"0..32\" = 8 }")),
    ] {
        result(&edit(&mut session, "apply", vec![command]));
    }
    let owned = object(vec![
        ("op", text("create")),
        ("kind", text("collection")),
        ("name", text("gap")),
        ("type", object(vec![("$type", text("length"))])),
    ]);
    let gap = "variables/gap.dsn#gap";
    for commands in [
        vec![
            owned,
            set(&format!("{gap}/scope"), desen("{ strict: true, paths: [layout.distribution.gap] }")),
            set(&format!("{gap}/entry:sm"), Json::Number(4.0)),
        ],
        vec![remove(&format!("{gap}/scope"))],
        vec![delete(&format!("{gap}/entry:sm"))],
        vec![delete(gap)],
    ] {
        result(&edit(&mut session, "apply", commands));
    }

    let mut human = Session::new();
    result(&call(&mut human, "open", vec![("files", object(token_files(STRICT_RADIUS)))]));
    result(&edit(&mut human, "apply", vec![remove(scope)]));
}

/// Shared agent pipeline item 5: a baseline collection retyped through the
/// named type it is written with is judged like a changed type line, by
/// what the type means rather than by its name.
#[test]
fn authoring_retyping_a_baseline_collection_through_its_named_type_is_policy_weakened() {
    let radius = "variables radius: Radius\n  scope strict appearance.border.radius\n  sm: 4\n  md: 8\n";
    let mut files = token_files(radius);
    files.push(("types.dsn", text("type Radius = length\n")));
    let mut session = Session::new();
    result(&open_scoped(&mut session, work_scope("existing", None, None), files));
    let revision = session.revision().unwrap();
    let alias = set("types.dsn#type:Radius/alias", object(vec![("$type", text("number"))]));
    let refused = edit(&mut session, "apply", vec![alias]);
    assert_eq!(weakened(&refused), changes(&[("changed", "variables/radius.dsn#radius/type")]));
    assert_eq!(session.revision().unwrap(), revision);
}

/// schema/04 `state.mode` (options `modes`): each mode of each axis the
/// package's collections declare is offered as the line's map with that
/// axis set to it, judged like any value; the line's own value is not.
#[test]
fn authoring_state_mode_offers_the_modes_of_the_declared_axes() {
    let color =
        "variables color: color\n  mode scheme: light | dark\n  ink\n    light: #000000\n    dark: #FFFFFF\n";
    let page = "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  state.mode: { scheme: light }\n";
    let files = vec![
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(page)),
        ("variables/color.dsn", text(color)),
    ];
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", object(files))]));
    let values = values_at(&mut session, "pages/home.dsn#home@state.mode");
    assert!(values.contains("{ scheme: dark }"), "{values:?}");
    assert!(!values.contains("{ scheme: light }"), "{values:?}");
}

/// 08 §8.3 item 4: a collection entry moves `before` or `after` another
/// entry of its own collection, which keeps its written order; any other
/// placement is refused.
#[test]
fn authoring_collection_entries_move_inside_their_collection() {
    let mut session = Session::new();
    result(&call(&mut session, "open", vec![("files", object(token_files(STRICT_RADIUS)))]));
    let space = "variables/space.dsn#space";
    let moved = |at: &str, target: &str| {
        object(vec![
            ("op", text("move")),
            ("target", text(&format!("{space}/entry:4"))),
            ("placement", object(vec![("at", text(at)), ("target", text(target))])),
        ])
    };
    let before = edit(&mut session, "apply", vec![moved("before", &format!("{space}/entry:2"))]);
    assert_eq!(source(result(&before), "variables/space.dsn"), "variables space: length\n  4: 4\n  2: 2\n");
    let after = edit(&mut session, "apply", vec![moved("after", &format!("{space}/entry:2"))]);
    assert_eq!(source(result(&after), "variables/space.dsn"), SPACE_TOKENS);
    for (at, target) in [("before", "variables/radius.dsn#radius/entry:sm"), ("inside", space)] {
        let refused = edit(&mut session, "apply", vec![moved(at, target)]);
        assert_eq!(code(&refused), "command-refused", "{}", refused.to_text());
    }
}

/// 08 §8.3: collections, entries and per-mode values are edited by the
/// general commands; renaming an entry rewrites every `var()` that names
/// it, and deleting a collection leaves its readers with D1104.
#[test]
fn authoring_collection_commands_edit_variables_files_and_their_readers() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let created = edit(
        &mut session,
        "apply",
        vec![object(vec![
            ("op", text("create")),
            ("kind", text("collection")),
            ("name", text("space")),
            ("type", object(vec![("$type", text("length"))])),
        ])],
    );
    assert_eq!(source(result(&created), "variables/space.dsn"), "variables space: length\n  entry-1: 0\n");
    let space = "variables/space.dsn#space";
    let set_entry = edit(
        &mut session,
        "apply",
        vec![
            set(&format!("{space}/entry:4"), Json::Number(4.0)),
            set("pages/home.dsn#home@layout.distribution.padding", desen("var(space.4)")),
        ],
    );
    assert!(source(result(&set_entry), "variables/space.dsn").contains("\n  4: 4\n"));
    let modes = edit(
        &mut session,
        "apply",
        vec![
            set(&format!("{space}/axis"), desen("{ name: density, modes: [compact, wide] }")),
            set(&format!("{space}/entry:4/mode:wide"), Json::Number(8.0)),
        ],
    );
    let written = source(result(&modes), "variables/space.dsn");
    assert!(written.contains("  mode density: compact | wide\n"), "{written}");
    assert!(written.contains("\n  4\n    compact: 4\n    wide: 8\n"), "{written}");
    let renamed = edit(&mut session, "apply", vec![rename(&format!("{space}/entry:4"), "md")]);
    let snapshot = result(&renamed);
    assert!(source(snapshot, "variables/space.dsn").contains("\n  md\n    compact: 4\n"));
    let page = source(snapshot, "pages/home.dsn");
    assert!(page.contains("var(space.md)") && !page.contains("var(space.4)"), "{page}");
    let deleted = edit(&mut session, "apply", vec![delete(space)]);
    let snapshot = result(&deleted);
    assert!(snapshot.get("files").unwrap().get("variables/space.dsn").is_none(), "{}", snapshot.to_text());
    let check = result(&call(&mut session, "check", Vec::new())).to_text();
    assert!(check.contains("D1104"), "{check}");
}

/// Shared agent pipeline item 6, plan A: in new work with a work scope a
/// literal design value (a colour, a spacing length, a font leaf) is a
/// blocking `token-literal` finding; screen sizes are not design values,
/// and a session without a work scope has no such finding.
#[test]
fn authoring_review_blocks_literal_design_values_in_new_work() {
    let files = || vec![("package.dsn", text(EMPTY_MANIFEST)), ("pages/page-1.dsn", text("page page-1\n"))];
    let card = "pages/page-1.dsn#start/card";
    let commands = || {
        vec![
            add("area", "pages/page-1.dsn", Some("start")),
            set("pages/page-1.dsn#start@geometry.size.width", Json::Number(390.0)),
            set("pages/page-1.dsn#start@geometry.size.height", Json::Number(844.0)),
            set("pages/page-1.dsn#start@structure.screen", Json::Bool(true)),
            add("inside", "pages/page-1.dsn#start", Some("card")),
            set(&format!("{card}@appearance.fill.color"), desen("#FF0000")),
            set(&format!("{card}@layout.distribution.padding"), Json::Number(16.0)),
            set(&format!("{card}@content.text.size"), Json::Number(14.0)),
        ]
    };
    let mut session = Session::new();
    let scope = work_scope("new", Some(&["package.dsn#manifest", "pages/page-1.dsn"]), None);
    result(&open_scoped(&mut session, scope, files()));
    result(&edit(&mut session, "apply", commands()));
    let review = reviewed(&mut session);
    let literal: BTreeSet<String> = findings(&review)
        .iter()
        .filter(|finding| finding.get("code") == Some(&text("token-literal")))
        .map(|finding| {
            assert_eq!(finding.get("blocking"), Some(&Json::Bool(true)), "{}", finding.to_text());
            word(finding.get("identity"))
        })
        .collect();
    let expected: BTreeSet<String> =
        ["appearance.fill.color", "layout.distribution.padding", "content.text.size"]
            .iter()
            .map(|key| format!("{card}@{key}"))
            .collect();
    assert_eq!(literal, expected, "{}", review.to_text());

    let mut human = Session::new();
    result(&call(&mut human, "open", vec![("files", object(files()))]));
    result(&edit(&mut human, "apply", commands()));
    assert!(!codes(&reviewed(&mut human)).contains(&"token-literal"));
}

// ---- DTCG token files: tokens-import and tokens-export (02 §8.12) ----

const DTCG_COLORS: &str = "variables color: color\n  mode scheme: light | dark\n  description \"Brand colours\"\n  group brand\n    description \"Brand\"\n  brand.primary\n    light: #0D99FF\n    dark: #0C8CE9\n  ink: #111111\n    deprecated \"Use brand.primary\"\n  link: var(color.brand.primary)\n";
const DTCG_SPACE: &str = "variables space: length\n  sm: 4\n  md: 8\n";
const DTCG_BORDER: &str =
    "variables border: desen::Border\n  default: { width: 1, color: #D9D9D9, style: solid }\n";
const DTCG_SHADOW: &str =
    "variables shadow: list<desen::Shadow>\n  card: [{ color: #00000033, x: 0, y: 2, blur: 4, spread: 0 }]\n";
const DTCG_TYPOGRAPHY: &str = "variables typography: desen::Typography\n  body: { font: sans, weight: 400, size: 16, line-height: 1.5, tracking: 0 }\n";
const DTCG_MOTION: &str =
    "variables motion: desen::Transition\n  quick: { duration: 150ms, delay: 0ms, easing: ease-out }\n";

/// The DTCG test collections, by file.
const DTCG_FILES: [(&str, &str); 6] = [
    ("variables/border.dsn", DTCG_BORDER),
    ("variables/color.dsn", DTCG_COLORS),
    ("variables/motion.dsn", DTCG_MOTION),
    ("variables/shadow.dsn", DTCG_SHADOW),
    ("variables/space.dsn", DTCG_SPACE),
    ("variables/typography.dsn", DTCG_TYPOGRAPHY),
];

fn tokens_import(session: &mut Session, files: Vec<(&str, Json)>, key: &str, path: &str) -> Json {
    let revision = session.revision().unwrap();
    call(
        session,
        "tokens-import",
        vec![("expected_revision", text(&revision)), ("files", object(files)), (key, text(path))],
    )
}

fn apply_proposal(session: &mut Session, proposal: &Json) -> Json {
    let revision = session.revision().unwrap();
    let proposal = proposal.get("proposal").cloned().unwrap_or(Json::Null);
    call(session, "apply", vec![("expected_revision", text(&revision)), ("proposal", proposal)])
}

fn exported(session: &mut Session) -> (String, Option<String>) {
    let response = call(session, "tokens-export", Vec::new());
    let exported = result(&response);
    let tokens = word(exported.get("tokens"));
    let resolver = match exported.get("resolver") {
        Some(Json::String(resolver)) => Some(resolver.clone()),
        _ => None,
    };
    (tokens, resolver)
}

/// The codes of a refused import's diagnostics, with how often each occurs.
fn refusal_codes(response: &Json) -> Vec<String> {
    assert_eq!(code(response), "tokens-invalid", "{}", response.to_text());
    let Some(Json::Array(diagnostics)) = response.get("error").unwrap().get("diagnostics") else {
        panic!("no diagnostics: {}", response.to_text())
    };
    diagnostics.iter().map(|d| word(d.get("code"))).collect()
}

/// readers.json §13 G1, G2: a package's export imports into an empty
/// package as the same collections in normal form, and exports again byte
/// for byte; the tokens cover colour, length, typography (with tracking),
/// border, shadow and transition, an alias, metadata and a mode axis.
#[test]
fn authoring_tokens_export_imports_into_an_empty_package_and_exports_byte_for_byte() {
    let mut origin = Session::new();
    let files: Vec<(&str, Json)> = DTCG_FILES.iter().map(|(path, source)| (*path, text(source))).collect();
    let opened = result(&open(&mut origin, files)).clone();
    let (tokens, resolver) = exported(&mut origin);
    let resolver = resolver.expect("a mode axis exports a resolver");
    assert!(tokens.ends_with('\n') && !tokens.contains('\r'), "{tokens}");
    assert_eq!(exported(&mut origin), (tokens.clone(), Some(resolver.clone())), "export is deterministic");

    let mut target = Session::new();
    result(&open(&mut target, Vec::new()));
    let proposal = tokens_import(
        &mut target,
        vec![("tokens.resolver.json", text(&resolver))],
        "resolver",
        "tokens.resolver.json",
    );
    let previewed = result(&proposal).clone();
    let applied = apply_proposal(&mut target, &previewed);
    let snapshot = result(&applied);
    for (path, _) in DTCG_FILES {
        assert_eq!(source(snapshot, path), source(&opened, path), "{path}");
    }
    assert_eq!(exported(&mut target), (tokens, Some(resolver.clone())));

    // G3: importing a package's own export changes nothing.
    let revision = target.revision().unwrap();
    let again = tokens_import(
        &mut target,
        vec![("tokens.resolver.json", text(&resolver))],
        "resolver",
        "tokens.resolver.json",
    );
    assert_eq!(result(&again).get("commands"), Some(&Json::Array(Vec::new())), "{}", again.to_text());
    assert_eq!(target.revision().unwrap(), revision);
}

/// readers.json §7: a Resolver modifier with two contexts becomes one
/// axis with two modes, `default` first, and exports back as one modifier.
#[test]
fn authoring_tokens_resolver_with_two_contexts_is_one_axis_with_two_modes_and_back() {
    let resolver = r##"{
  "version": "2025.10",
  "name": "acme/brand",
  "sets": {"base": {"sources": [{"color": {"$type": "color", "surface": {"$value": {"colorSpace": "srgb", "components": [1, 1, 1]}}}}]}},
  "modifiers": {"theme": {"contexts": {
    "dark": [{"color": {"$type": "color", "surface": {"$value": {"colorSpace": "srgb", "components": [0, 0, 0]}}}}],
    "light": [{"color": {"$type": "color", "surface": {"$value": {"colorSpace": "srgb", "components": [1, 1, 1]}}}}]
  }, "default": "light"}},
  "resolutionOrder": [{"$ref": "#/sets/base"}, {"$ref": "#/modifiers/theme"}]
}"##;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let proposal = tokens_import(
        &mut session,
        vec![("brand.resolver.json", text(resolver))],
        "resolver",
        "brand.resolver.json",
    );
    let previewed = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &previewed);
    assert_eq!(
        source(result(&applied), "variables/color.dsn"),
        "variables color: color\n  mode theme: light | dark\n  surface\n    light: #FFFFFF\n    dark: #000000\n"
    );
    let (_, exported_resolver) = exported(&mut session);
    let back = json::parse(&exported_resolver.expect("a resolver")).unwrap();
    let theme = back.get("modifiers").and_then(|m| m.get("theme")).expect("one modifier `theme`");
    let Some(Json::Object(contexts)) = theme.get("contexts") else { panic!("{}", back.to_text()) };
    assert_eq!(contexts.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["light", "dark"]);
    assert_eq!(theme.get("default"), Some(&text("light")));
}

/// readers.json §2–§4: what Desen does not represent is refused with its
/// code and changes nothing: `rem`, a colour outside sRGB, a name that is
/// not a Desen NAME, an alias cycle (each member) and a `$ref` to a part
/// of a value.
#[test]
fn authoring_tokens_import_refuses_what_desen_does_not_represent() {
    let srgb = r#"{"colorSpace": "srgb", "components": [1, 0, 0]}"#;
    let bad_name = format!(r#"{{"color": {{"$type": "color", "Bad Name": {{"$value": {srgb}}}}}}}"#);
    let part_ref = format!(
        r##"{{"color": {{"$type": "color", "red": {{"$value": {srgb}}}}}, "level": {{"$type": "number", "r": {{"$ref": "#/color/red/$value/components/0"}}}}}}"##
    );
    let cases: [(&str, &str, usize); 5] = [
        (r#"{"space": {"$type": "dimension", "sm": {"$value": {"value": 1, "unit": "rem"}}}}"#, "D4607", 1),
        (
            r#"{"color": {"$type": "color", "red": {"$value": {"colorSpace": "display-p3", "components": [1, 0, 0]}}}}"#,
            "D4607",
            1,
        ),
        (&bad_name, "D4606", 1),
        (
            r#"{"color": {"$type": "color", "a": {"$value": "{color.b}"}, "b": {"$value": "{color.a}"}}}"#,
            "D4604",
            2,
        ),
        (&part_ref, "D4607", 1),
    ];
    for (file, expected, count) in cases {
        let mut session = Session::new();
        result(&open(&mut session, Vec::new()));
        let revision = session.revision().unwrap();
        let refused =
            tokens_import(&mut session, vec![("x.tokens.json", text(file))], "tokens", "x.tokens.json");
        let codes = refusal_codes(&refused);
        assert_eq!(codes.iter().filter(|c| *c == expected).count(), count, "{file}: {codes:?}");
        assert_eq!(session.revision().unwrap(), revision, "{file}");
    }
}

/// Shared agent pipeline item 5: an import is ordinary commands judged by
/// the work scope; a `selection` session may add a collection but not
/// change an existing one.
#[test]
fn authoring_tokens_import_in_a_selection_session_adds_collections_but_changes_none() {
    let mut session = Session::new();
    let scope = work_scope("selection", Some(&["pages/home.dsn#home"]), None);
    result(&open_scoped(&mut session, scope, token_files(STRICT_RADIUS)));
    let revision = session.revision().unwrap();
    let changed = r#"{"radius": {"$type": "dimension", "sm": {"$value": {"value": 6, "unit": "px"}}}}"#;
    let refused =
        tokens_import(&mut session, vec![("r.tokens.json", text(changed))], "tokens", "r.tokens.json");
    assert!(matches!(code(&refused), "out-of-scope" | "policy-weakened"), "{}", refused.to_text());
    assert_eq!(session.revision().unwrap(), revision);

    let added = r#"{"gap": {"$type": "dimension", "sm": {"$value": {"value": 4, "unit": "px"}}}}"#;
    let proposal =
        tokens_import(&mut session, vec![("g.tokens.json", text(added))], "tokens", "g.tokens.json");
    let previewed = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &previewed);
    assert_eq!(source(result(&applied), "variables/gap.dsn"), "variables gap: length\n  sm: 4\n");
}

/// Format §6.4.2: `$extends` is materialized as a deep merge: the base's
/// members first, in its order, a local token at the same path replacing
/// the inherited one whole, new local members after them; a group that
/// contains itself through its base is D4604.
#[test]
fn authoring_tokens_import_materializes_extends_as_a_deep_merge() {
    let file = r#"{
  "input": {"$type": "dimension", "field": {"width": {"$value": {"value": 12, "unit": "px"}}, "height": {"$value": {"value": 4, "unit": "px"}}}},
  "amount": {"$extends": "{input}", "field": {"width": {"$value": {"value": 100, "unit": "px"}}}, "gap": {"$value": {"value": 2, "unit": "px"}}}
}"#;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let proposal =
        tokens_import(&mut session, vec![("x.tokens.json", text(file))], "tokens", "x.tokens.json");
    let previewed = result(&proposal).clone();
    let snapshot = result(&apply_proposal(&mut session, &previewed)).clone();
    assert_eq!(
        source(&snapshot, "variables/amount.dsn"),
        "variables amount: length\n  field.width: 100\n  field.height: 4\n  gap: 2\n"
    );
    assert_eq!(
        source(&snapshot, "variables/input.dsn"),
        "variables input: length\n  field.width: 12\n  field.height: 4\n"
    );

    let nested = r#"{"base":{"field":{"$type":"number","n":{"$value":1},"m":{"$value":2}}},"derived":{"$extends":"{base}","field":{"n":{"$value":3}}}}"#;
    let mut nested_session = Session::new();
    result(&open(&mut nested_session, Vec::new()));
    let proposal =
        tokens_import(&mut nested_session, vec![("nested.json", text(nested))], "tokens", "nested.json");
    let preview = result(&proposal).clone();
    let applied = apply_proposal(&mut nested_session, &preview);
    assert_eq!(
        source(result(&applied), "variables/derived.dsn"),
        "variables derived: number\n  field.n: 3\n  field.m: 2\n"
    );

    let cyclic = r#"{"a": {"$extends": "{c}"}, "c": {"$type": "number", "d": {"$extends": "{a}"}, "n": {"$value": 1}}}"#;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let refused =
        tokens_import(&mut session, vec![("x.tokens.json", text(cyclic))], "tokens", "x.tokens.json");
    assert_eq!(refusal_codes(&refused), ["D4604"]);
    let conflict = r#"{"base":{"$type":"number","n":{"$value":1}},"derived":{"$extends":"{base}","$type":"dimension","n":{"$value":{"value":2,"unit":"px"}}}}"#;
    let revision = session.revision().unwrap();
    let refused =
        tokens_import(&mut session, vec![("conflict.json", text(conflict))], "tokens", "conflict.json");
    assert_eq!(refusal_codes(&refused), ["D4604"]);
    assert_eq!(session.revision().unwrap(), revision);
}

/// 02 §8.12 item 4: an alias to a collection the file does not have names
/// an entry of the destination package, whole or as a composite field,
/// when the entry exists with a compatible type; a missing entry, another
/// type and a collection the file has are D4604.
#[test]
fn authoring_tokens_import_aliases_an_entry_of_the_destination_package() {
    let colors = || vec![("variables/color.dsn", text("variables color: color\n  brand: #0D99FF\n"))];
    let file = r#"{
  "accent": {"$type": "color", "main": {"$value": "{color.brand}"}},
  "border": {"$type": "border", "default": {"$value": {"color": "{color.brand}", "width": {"value": 1, "unit": "px"}, "style": "solid"}}}
}"#;
    let mut session = Session::new();
    result(&open(&mut session, colors()));
    let proposal =
        tokens_import(&mut session, vec![("x.tokens.json", text(file))], "tokens", "x.tokens.json");
    let previewed = result(&proposal).clone();
    let snapshot = result(&apply_proposal(&mut session, &previewed)).clone();
    assert_eq!(
        source(&snapshot, "variables/accent.dsn"),
        "variables accent: color\n  main: var(color.brand)\n"
    );
    assert_eq!(
        source(&snapshot, "variables/border.dsn"),
        "variables border: desen::Border\n  default: { width: 1, color: var(color.brand), style: solid }\n"
    );

    for file in [
        r#"{"accent": {"$type": "color", "x": {"$value": "{color.none}"}}}"#,
        r#"{"size": {"x": {"$type": "dimension", "$value": "{color.brand}"}}}"#,
        r#"{"color": {"$type": "color", "x": {"$value": "{color.brand}"}}}"#,
    ] {
        let mut session = Session::new();
        result(&open(&mut session, colors()));
        let refused =
            tokens_import(&mut session, vec![("x.tokens.json", text(file))], "tokens", "x.tokens.json");
        assert_eq!(refusal_codes(&refused), ["D4604"], "{file}");
    }
}

/// Resolver §4.2: a source may point into a supplied file beside the
/// resolver, by a path relative to the resolver's folder; the file system
/// is never read.
#[test]
fn authoring_tokens_resolver_reads_pointers_into_a_supplied_file() {
    let resolver = r##"{
  "version": "2025.10",
  "sets": {"base": {"sources": [{"$ref": "brand.json#/base"}]}},
  "modifiers": {"theme": {"contexts": {
    "light": [{"$ref": "brand.json#/light"}],
    "dark": [{"$ref": "./brand.json#/dark"}]
  }, "default": "light"}},
  "resolutionOrder": [{"$ref": "#/sets/base"}, {"$ref": "#/modifiers/theme"}]
}"##;
    let white =
        r#"{"$type": "color", "surface": {"$value": {"colorSpace": "srgb", "components": [1, 1, 1]}}}"#;
    let black =
        r#"{"$type": "color", "surface": {"$value": {"colorSpace": "srgb", "components": [0, 0, 0]}}}"#;
    let brand = format!(
        r#"{{"base": {{"color": {white}}}, "light": {{"color": {white}}}, "dark": {{"color": {black}}}}}"#
    );
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let files = vec![("tokens/brand.resolver.json", text(resolver)), ("tokens/brand.json", text(&brand))];
    let proposal = tokens_import(&mut session, files, "resolver", "tokens/brand.resolver.json");
    let previewed = result(&proposal).clone();
    let snapshot = result(&apply_proposal(&mut session, &previewed)).clone();
    assert_eq!(
        source(&snapshot, "variables/color.dsn"),
        "variables color: color\n  mode theme: light | dark\n  surface\n    light: #FFFFFF\n    dark: #000000\n"
    );
}

/// Resolver §4.2.2: the sibling members of a source's `$ref` object replace
/// the same-named members of what it names, shallowly: `space` is replaced
/// whole, `radius` kept.
#[test]
fn authoring_tokens_resolver_applies_source_overrides_shallowly() {
    let resolver = r##"{
  "version": "2025.10",
  "$defs": {"base": {
    "space": {"$type": "dimension", "sm": {"$value": {"value": 4, "unit": "px"}}, "md": {"$value": {"value": 8, "unit": "px"}}},
    "radius": {"$type": "dimension", "sm": {"$value": {"value": 2, "unit": "px"}}}
  }},
  "sets": {"base": {"sources": [{"$ref": "#/$defs/base", "space": {"$type": "dimension", "md": {"$value": {"value": 12, "unit": "px"}}}}]}},
  "resolutionOrder": [{"$ref": "#/sets/base"}]
}"##;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let proposal =
        tokens_import(&mut session, vec![("r.resolver.json", text(resolver))], "resolver", "r.resolver.json");
    let previewed = result(&proposal).clone();
    let snapshot = result(&apply_proposal(&mut session, &previewed)).clone();
    assert_eq!(source(&snapshot, "variables/space.dsn"), "variables space: length\n  md: 12\n");
    assert_eq!(source(&snapshot, "variables/radius.dsn"), "variables radius: length\n  sm: 2\n");
}

/// 02 §8.12 item 2: a `run.desen` source must say what its `$value` says;
/// a stale one is refused, in a Format file and in any resolver mode, and a
/// current one imports as written.
#[test]
fn authoring_tokens_import_refuses_a_stale_run_desen_source() {
    let tree = |points: &str| {
        format!(
            r#"{{"easing": {{"$type": "cubicBezier", "out": {{"$value": {points}, "$extensions": {{"run.desen": {{"value": "ease-out"}}}}}}}}}}"#
        )
    };
    let (current, stale) = (tree("[0, 0, 0.58, 1]"), tree("[0.1, 0.2, 0.3, 1]"));
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let revision = session.revision().unwrap();
    let refused =
        tokens_import(&mut session, vec![("x.tokens.json", text(&stale))], "tokens", "x.tokens.json");
    assert_eq!(refusal_codes(&refused), ["D4603"]);
    assert_eq!(session.revision().unwrap(), revision);

    let resolver = format!(
        r##"{{"version": "2025.10", "modifiers": {{"theme": {{"contexts": {{"light": [{current}], "dark": [{stale}]}}, "default": "light"}}}}, "resolutionOrder": [{{"$ref": "#/modifiers/theme"}}]}}"##
    );
    let refused = tokens_import(
        &mut session,
        vec![("t.resolver.json", text(&resolver))],
        "resolver",
        "t.resolver.json",
    );
    assert_eq!(refusal_codes(&refused), ["D4603"]);

    let proposal =
        tokens_import(&mut session, vec![("x.tokens.json", text(&current))], "tokens", "x.tokens.json");
    let previewed = result(&proposal).clone();
    let snapshot = result(&apply_proposal(&mut session, &previewed)).clone();
    assert_eq!(
        source(&snapshot, "variables/easing.dsn"),
        "variables easing: desen::Easing\n  out: ease-out\n"
    );
}

/// 10 §2.2: an export refusal names the entry it is about by its identity.
#[test]
fn authoring_tokens_export_refusal_names_the_entry_identity() {
    let mut session = Session::new();
    let files = vec![("variables/space.dsn", text("variables space: length\n  sm: 4\n  half: 50%\n"))];
    result(&open(&mut session, files));
    let response =
        call(&mut session, "tokens-export", vec![("collections", Json::Array(vec![text("space")]))]);
    assert_eq!(code(&response), "tokens-unrepresentable", "{}", response.to_text());
    let Some(Json::Array(diagnostics)) = response.get("error").unwrap().get("diagnostics") else {
        panic!("no diagnostics: {}", response.to_text())
    };
    let identities: Vec<Option<&Json>> = diagnostics.iter().map(|d| d.get("identity")).collect();
    assert_eq!(identities, [Some(&text("variables/space.dsn#space/entry:half"))], "{}", response.to_text());
}

/// `tokens-import` and `tokens-export` are methods of the protocol, so a
/// host's MCP tool and `capabilities` list them.
#[test]
fn authoring_capabilities_list_the_token_file_methods() {
    let response = call(&mut Session::new(), "capabilities", Vec::new());
    let Some(Json::Array(methods)) = result(&response).get("methods") else {
        panic!("{}", response.to_text())
    };
    for method in ["tokens-import", "tokens-export"] {
        assert!(methods.contains(&text(method)), "{method}: {}", response.to_text());
    }
}

#[test]
fn authoring_modes_see_vendored_sources_after_commands() {
    let manifest = format!("{MANIFEST}  uses\n    ui: \"acme/ui@0.1.0\"\n");
    let page = format!("{PAGE}    state.mode: {{ brand: dark }}\n");
    let files = object(vec![
        ("package.dsn", text(&manifest)),
        ("pages/home.dsn", text(&page)),
        (
            "packages/ui/package.dsn",
            text("desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n"),
        ),
        (
            "packages/ui/variables/tone.dsn",
            text(
                "variables tone: color\n  mode density: compact | wide\n  base\n    compact: #FFFFFF\n    wide: #000000\n",
            ),
        ),
    ]);
    let warnings = |result: &Json| {
        let Some(Json::Array(diagnostics)) = result.get("diagnostics") else {
            panic!("no diagnostic array: {result:?}");
        };
        diagnostics
            .iter()
            .filter_map(|d| {
                let code = d.get("code")?;
                matches!(code, Json::String(c) if c == "D2207" || c == "D2208").then_some(code.clone())
            })
            .collect::<Vec<_>>()
    };
    let mut session = Session::new();
    let opened = call(&mut session, "open", vec![("files", files)]);
    assert_eq!(warnings(result(&opened)), [text("D2207")]);
    assert_eq!(warnings(result(&call(&mut session, "check", Vec::new()))), [text("D2207")]);
    let changed = edit(
        &mut session,
        "apply",
        vec![set(
            "pages/home.dsn#home/title@state.mode",
            object(vec![("$desen", text("{ density: wide }"))]),
        )],
    );
    assert!(warnings(result(&changed)).is_empty(), "{}", changed.to_text());
    let values = values_at(&mut session, "pages/home.dsn#home/title@state.mode");
    assert!(values.contains("{ density: compact }"), "{values:?}");
    let changed = edit(
        &mut session,
        "apply",
        vec![set("pages/home.dsn#home/title@state.mode", object(vec![("$desen", text("{ density: dim }"))]))],
    );
    assert_eq!(warnings(result(&changed)), [text("D2208")]);
}

#[test]
fn dtcg_remainder_context_extends() {
    let resolver = r##"{
      "version":"2025.10",
      "sets":{"base":{"sources":[{
        "basewhite":{"$type":"dimension","sm":{"$value":{"value":4,"unit":"px"}}},
        "baseblack":{"$type":"dimension","sm":{"$value":{"value":8,"unit":"px"}}}
      }]}},
      "modifiers":{"theme":{"default":"light","contexts":{
        "light":[{"space":{"$extends":"{basewhite}"}}],
        "dark":[{"space":{"$extends":"{baseblack}"}}]
      }}},
      "resolutionOrder":[{"$ref":"#/sets/base"},{"$ref":"#/modifiers/theme"}]
    }"##;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let proposal =
        tokens_import(&mut session, vec![("t.resolver.json", text(resolver))], "resolver", "t.resolver.json");
    let preview = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &preview);
    assert_eq!(
        source(result(&applied), "variables/space.dsn"),
        "variables space: length\n  mode theme: light | dark\n  sm\n    light: 4\n    dark: 8\n"
    );
    let resolver = r##"{"version":"2025.10","sets":{"base":{"sources":[{"base":{"$type":"number","n":{"$value":1},"m":{"$value":2}},"derived":{"$ref":"#/base"}}]}},"modifiers":{"theme":{"default":"light","contexts":{"light":[{"derived":{"n":{"$type":"number","$value":3}}}],"dark":[{"derived":{"n":{"$type":"number","$value":4}}}]}}},"resolutionOrder":[{"$ref":"#/sets/base"},{"$ref":"#/modifiers/theme"}]}"##;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let proposal = tokens_import(
        &mut session,
        vec![("ref.resolver.json", text(resolver))],
        "resolver",
        "ref.resolver.json",
    );
    let preview = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &preview);
    assert_eq!(
        source(result(&applied), "variables/derived.dsn"),
        "variables derived: number\n  mode theme: light | dark\n  n\n    light: 3\n    dark: 4\n  m: 2\n"
    );
}

#[test]
fn dtcg_remainder_external_list_shape() {
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![
            ("variables/shadow.dsn", text(DTCG_SHADOW)),
            (
                "variables/one.dsn",
                text(
                    "variables one: desen::Shadow\n  card: { color: #00000033, x: 0, y: 2, blur: 4, spread: 0 }\n",
                ),
            ),
        ],
    ));
    let file =
        r#"{"fx":{"$type":"shadow","direct":{"$value":"{shadow.card}"},"chained":{"$value":"{fx.direct}"}}}"#;
    let proposal = tokens_import(&mut session, vec![("x.json", text(file))], "tokens", "x.json");
    let preview = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &preview);
    assert_eq!(
        source(result(&applied), "variables/fx.dsn"),
        "variables fx: list<desen::Shadow>\n  direct: var(shadow.card)\n  chained: var(fx.direct)\n"
    );
    let mixed = r#"{"mix":{"$type":"shadow","array":{"$value":"{shadow.card}"},"single":{"$value":"{one.card}"},"chain":{"$value":"{mix.single}"}}}"#;
    let proposal = tokens_import(&mut session, vec![("mixed.json", text(mixed))], "tokens", "mixed.json");
    let preview = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &preview);
    assert_eq!(
        source(result(&applied), "variables/mix.dsn"),
        "variables mix: list<desen::Shadow>\n  array: var(shadow.card)\n  single: [var(one.card)]\n  chain: var(mix.single)\n"
    );
    let invalid = r#"{"bad":{"$type":"shadow","card":{"$value":["{fx.chained}"]}}}"#;
    let revision = session.revision().unwrap();
    let refused = tokens_import(&mut session, vec![("bad.json", text(invalid))], "tokens", "bad.json");
    assert_eq!(refusal_codes(&refused), ["D4604"]);
    assert_eq!(session.revision().unwrap(), revision);
}

#[test]
fn dtcg_remainder_stale_nondefault_mode() {
    let current = r##"{"color":{"$type":"color","ink":{"$value":{"colorSpace":"srgb","components":[1,0,0]},"$extensions":{"run.desen":{"value":"#FF0000"}}}}}"##;
    let stale = r##"{"color":{"$type":"color","ink":{"$value":{"colorSpace":"srgb","components":[0,0,1]},"$extensions":{"run.desen":{"value":"#FF0000"}}}}}"##;
    let resolver = format!(
        r##"{{"version":"2025.10","modifiers":{{"theme":{{"default":"light","contexts":{{"light":[{current}],"dark":[{stale}]}}}}}},"resolutionOrder":[{{"$ref":"#/modifiers/theme"}}]}}"##
    );
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let revision = session.revision().unwrap();
    let refused = tokens_import(
        &mut session,
        vec![("t.resolver.json", text(&resolver))],
        "resolver",
        "t.resolver.json",
    );
    assert_eq!(refusal_codes(&refused), ["D4603"]);
    assert_eq!(session.revision().unwrap(), revision);
}

#[test]
fn dtcg_remainder_dependency_font() {
    let asset = object(vec![("base64", text(&base64::encode(&[0, 1, 0, 0]))), ("mime", text("font/ttf"))]);
    let manifest = format!("{MANIFEST}  uses\n    ui: \"acme/ui@0.1.0\"\n");
    let mut session = Session::new();
    let files = object(vec![
        ("package.dsn", text(&manifest)),
        ("pages/home.dsn", text(PAGE)),
        (
            "packages/ui/package.dsn",
            text("desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n"),
        ),
        ("packages/ui/assets/fonts/serif/400.ttf", asset),
    ]);
    result(&call(&mut session, "open", vec![("files", files)]));
    let file = r#"{"font":{"$type":"fontFamily","body":{"$value":"ui::serif"}}}"#;
    let proposal = tokens_import(&mut session, vec![("font.json", text(file))], "tokens", "font.json");
    let preview = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &preview);
    assert_eq!(source(result(&applied), "variables/font.dsn"), "variables font: font\n  body: ui::serif\n");
}

#[test]
fn dtcg_materializes_effective_group_reference_views() {
    for file in [
        r#"{"base":{"child":{"$type":"number","n":{"$value":1},"m":{"$value":2}}},"other":{"$extends":"{derived.child}"},"derived":{"$extends":"{base}"}}"#,
        r##"{"base":{"child":{"$type":"number","n":{"$value":1},"m":{"$value":2}}},"other":{"$ref":"#/derived/child"},"derived":{"$extends":"{base}"}}"##,
    ] {
        let mut session = Session::new();
        result(&open(&mut session, Vec::new()));
        let proposal = tokens_import(&mut session, vec![("x.json", text(file))], "tokens", "x.json");
        let preview = result(&proposal).clone();
        let applied = apply_proposal(&mut session, &preview);
        assert_eq!(
            source(result(&applied), "variables/other.dsn"),
            "variables other: number\n  n: 1\n  m: 2\n"
        );
    }
    let file = r#"{"base":{"child":{"$type":"number","n":{"$value":1},"m":{"$value":2}}},"derived":{"$extends":"{base}","child":{"n":{"$value":3}}},"other":{"$extends":"{derived.child}"}}"#;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let proposal = tokens_import(&mut session, vec![("x.json", text(file))], "tokens", "x.json");
    let preview = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &preview);
    assert_eq!(source(result(&applied), "variables/other.dsn"), "variables other: number\n  n: 3\n  m: 2\n");

    let file = r#"{"a":{"$extends":"{a.child}","child":{"$type":"number","n":{"$value":1}}}}"#;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let proposal = tokens_import(&mut session, vec![("x.json", text(file))], "tokens", "x.json");
    let preview = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &preview);
    assert_eq!(source(result(&applied), "variables/a.dsn"), "variables a: number\n  n: 1\n  child.n: 1\n");

    let resolver = r##"{"version":"2025.10","sets":{"base":{"sources":[{"base":{"child":{"$type":"number","n":{"$value":1},"m":{"$value":2}}},"derived":{"$extends":"{base}","child":{"n":{"$value":3}}},"other":{"$extends":"{derived.child}"}}]}},"modifiers":{"theme":{"default":"light","contexts":{"light":[{"base":{"child":{"m":{"$value":4}}}}],"dark":[{"base":{"child":{"m":{"$value":5}}}}]}}},"resolutionOrder":[{"$ref":"#/sets/base"},{"$ref":"#/modifiers/theme"}]}"##;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let proposal =
        tokens_import(&mut session, vec![("x.resolver.json", text(resolver))], "resolver", "x.resolver.json");
    let preview = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &preview);
    assert_eq!(
        source(result(&applied), "variables/other.dsn"),
        "variables other: number\n  mode theme: light | dark\n  n: 3\n  m\n    light: 4\n    dark: 5\n"
    );

    for file in [
        r#"{"a":{"$extends":"{b}"},"b":{"$extends":"{a}"}}"#,
        r#"{"base":{"child":{"$extends":"{other}"}},"derived":{"$extends":"{base}"},"other":{"$extends":"{derived.child}"}}"#,
    ] {
        let mut session = Session::new();
        result(&open(&mut session, Vec::new()));
        let revision = session.revision();
        let refused = tokens_import(&mut session, vec![("cycle.json", text(file))], "tokens", "cycle.json");
        assert!(refusal_codes(&refused).iter().any(|code| code == "D4604"), "{}", refused.to_text());
        assert_eq!(session.revision(), revision);
    }
}

#[test]
fn dtcg_resolver_preserves_a_virtual_group_reference_before_source_overrides() {
    let resolver = r##"{"version":"2025.10","sets":{"base":{"sources":[{"base":{"child":{"$type":"number","n":{"$value":1},"m":{"$value":2}}},"derived":{"$extends":"{base}"},"other":{"$ref":"#/derived/child"}},{"other":{"n":{"$type":"number","$value":3}}}]}},"resolutionOrder":[{"$ref":"#/sets/base"}]}"##;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let proposal =
        tokens_import(&mut session, vec![("x.resolver.json", text(resolver))], "resolver", "x.resolver.json");
    let preview = result(&proposal).clone();
    let applied = apply_proposal(&mut session, &preview);
    assert_eq!(source(result(&applied), "variables/other.dsn"), "variables other: number\n  n: 3\n  m: 2\n");
}

const COMPOSITE_SHADOW: &str = r##"{"color":{"colorSpace":"srgb","components":[0,0,0]},"offsetX":{"value":0,"unit":"px"},"offsetY":{"value":2,"unit":"px"},"blur":{"value":4,"unit":"px"},"spread":{"value":0,"unit":"px"}}"##;

#[test]
fn dtcg_shadow_array_aliases_keep_single_values_when_the_collection_is_promoted() {
    let shadow = COMPOSITE_SHADOW;
    let file = format!(
        r##"{{"mix":{{"$type":"shadow","one":{{"$value":{shadow}}},"chain":{{"$value":"{{mix.one}}"}},"stack":{{"$value":["{{mix.chain}}",{shadow}]}}}}}}"##
    );
    shadow_roundtrip(&file);
}

#[test]
fn dtcg_shadow_array_element_pointers_roundtrip_without_flattening() {
    let shadow = COMPOSITE_SHADOW;
    let file = format!(
        r##"{{"mix":{{"$type":"shadow","stack":{{"$value":[{shadow},{shadow}]}},"picked":{{"$value":{{"$ref":"#/mix/stack/$value/1"}}}}}}}}"##
    );
    shadow_roundtrip(&file);
}

fn shadow_roundtrip(file: &str) {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let preview =
        result(&tokens_import(&mut session, vec![("shadow.json", text(file))], "tokens", "shadow.json"))
            .clone();
    let applied = apply_proposal(&mut session, &preview);
    let original = source(result(&applied), "variables/mix.dsn");
    let (tokens, resolver) = exported(&mut session);
    assert_eq!(resolver, None);
    let token_tree = crate::tokens::format::parse(&tokens).unwrap();
    let read = crate::tokens::format::read(&token_tree);
    assert!(
        read.is_valid(),
        "exported references must resolve as single shadows: {:?}\n{tokens}",
        read.findings
    );
    let revision = session.revision().unwrap();
    let preview = tokens_import(&mut session, vec![("again.json", text(&tokens))], "tokens", "again.json");
    assert_eq!(
        result(&preview).get("commands"),
        Some(&Json::Array(Vec::new())),
        "own export must preserve alias intent and values: {}",
        preview.to_text()
    );
    assert_eq!(session.revision().unwrap(), revision);
    let mut target = Session::new();
    result(&open(&mut target, Vec::new()));
    let preview =
        result(&tokens_import(&mut target, vec![("again.json", text(&tokens))], "tokens", "again.json"))
            .clone();
    let applied = apply_proposal(&mut target, &preview);
    assert_eq!(source(result(&applied), "variables/mix.dsn"), original);
    assert_eq!(exported(&mut target), (tokens, None));
}

#[test]
fn dtcg_run_desen_reference_aliases_are_checked_in_every_resolved_context() {
    let wrong = r##"{"n":{"$type":"number","a":{"$value":1},"b":{"$value":2},"picked":{"$value":"{n.a}","$extensions":{"run.desen":{"value":"var(n.b)"}}}}}"##;
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let revision = session.revision();
    let equivalent = r##"{"n":{"$type":"number","a":{"$value":1},"b":{"$value":2},"route":{"$value":"{n.a}"},"picked":{"$value":"{n.a}","$extensions":{"run.desen":{"value":"var(n.route)"}}}}}"##;
    let same = tokens_import(&mut session, vec![("same.json", text(equivalent))], "tokens", "same.json");
    assert!(same.get("result").is_some(), "an equivalent alias source is current: {}", same.to_text());
    let refused = tokens_import(&mut session, vec![("wrong.json", text(wrong))], "tokens", "wrong.json");
    assert!(
        refused.get("error").is_some(),
        "a different reference is stale, even when the token itself aliases: {}",
        refused.to_text()
    );
    assert_eq!(refusal_codes(&refused), ["D4603"]);
    assert_eq!(session.revision(), revision);
    let base = r##"{"n":{"$type":"number","a":{"$value":1},"b":{"$value":2},"route":{"$value":"{n.a}"},"picked":{"$value":"{n.a}","$extensions":{"run.desen":{"value":"var(n.route)"}}}}}"##;
    let resolver = format!(
        r##"{{"version":"2025.10","sets":{{"base":{{"sources":[{base}]}}}},"modifiers":{{"theme":{{"default":"light","contexts":{{"light":[{{"n":{{"route":{{"$value":"{{n.a}}"}}}}}}],"dark":[{{"n":{{"route":{{"$value":"{{n.b}}"}}}}}}]}}}}}},"resolutionOrder":[{{"$ref":"#/sets/base"}},{{"$ref":"#/modifiers/theme"}}]}}"##
    );
    let refused = tokens_import(&mut session, vec![("mode.json", text(&resolver))], "resolver", "mode.json");
    assert_eq!(refusal_codes(&refused), ["D4603"]);
    assert_eq!(session.revision(), revision);
    let valid = resolver.replace(r#""picked":{"$value":"{n.a}""#, r#""picked":{"$value":"{n.route}""#);
    let proposal = tokens_import(&mut session, vec![("valid.json", text(&valid))], "resolver", "valid.json");
    result(&proposal);
}

#[test]
fn dtcg_shadow_pointer_contexts_never_silently_choose_a_first_mode() {
    let one = "{ color: #000000, x: 0, y: 2, blur: 4, spread: 0 }";
    let two = "{ color: #FFFFFF, x: 0, y: 3, blur: 6, spread: 0 }";
    let stacks = format!(
        "variables stacks: list<desen::Shadow>\n  mode scheme: light | dark\n  stack\n    light: [{one}, {two}]\n    dark: [{two}]\n"
    );
    let picked = "variables picked: desen::Shadow\n  mode scheme: light | dark\n  one\n    light: var(stacks.stack, [1])\n    dark: var(stacks.stack, [0])\n";
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![("variables/stacks.dsn", text(&stacks)), ("variables/picked.dsn", text(picked))],
    ));
    let before = session.revision();
    let (_, resolver) = exported(&mut session);
    let resolver = resolver.expect("mode resolver");
    let proposal = tokens_import(&mut session, vec![("r.json", text(&resolver))], "resolver", "r.json");
    assert_eq!(result(&proposal).get("commands"), Some(&Json::Array(Vec::new())), "{}", proposal.to_text());
    assert_eq!(session.revision(), before);

    let routed = format!(
        "variables fx: list<desen::Shadow>\n  mode scheme: light | dark\n  a: [{one}]\n  b: [{two}]\n  route\n    light: var(fx.a)\n    dark: var(fx.b)\n"
    );
    let same_axis_static = format!("{routed}  picked: [var(fx.route, [0])]\n");
    let missing_in_dark = format!(
        "variables fx: list<desen::Shadow>\n  mode scheme: light | dark\n  stack\n    light: [{one}, {two}]\n    dark: [{one}]\n  picked: [var(fx.stack, [1])]\n"
    );
    for files in [
        vec![("variables/fx.dsn", text(&same_axis_static))],
        vec![
            ("variables/fx.dsn", text(&routed)),
            ("variables/picked.dsn", text("variables picked: desen::Shadow\n  chosen: var(fx.route, [0])\n")),
        ],
        vec![("variables/fx.dsn", text(&missing_in_dark))],
    ] {
        let mut session = Session::new();
        result(&open(&mut session, files));
        let refused = call(&mut session, "tokens-export", Vec::new());
        assert_eq!(code(&refused), "tokens-unrepresentable", "{}", refused.to_text());
        let diagnostics = refused.get("error").unwrap().get("diagnostics").unwrap();
        assert!(diagnostics.to_text().contains("D4612"));
    }
}

fn open_reference_operands(states: &str, types: &str) -> Session {
    let mut session = Session::new();
    let page = PAGE.replace(
        "  structure.screen: true",
        &format!("  state.local: {{ {states} }}\n  structure.screen: true"),
    );
    let mut files = vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))];
    if !types.is_empty() {
        files.push(("types.dsn", text(types)));
    }
    result(&call(&mut session, "open", vec![("files", object(files))]));
    reference_fixture_clean(&mut session);
    session
}

fn reference_operation(
    session: &mut Session,
    builder: &Json,
    navigation: &Json,
    kind: &str,
    field: Option<&str>,
    tree: bool,
) -> Json {
    let Some(Json::Array(operations)) = navigation.get("operations") else {
        panic!("no offered reference operations: {navigation:#?}")
    };
    let operation = operations
        .iter()
        .find(|operation| {
            operation.get("kind") == Some(&text(kind))
                && operation.get("field") == Some(&field.map_or(Json::Null, text))
                && operation.get("tree") == Some(&Json::Bool(tree))
        })
        .unwrap_or_else(|| panic!("{kind}/{field:?}/{tree} not offered: {operations:#?}"));
    let revision = session.revision().unwrap();
    result(&call(
        session,
        "builder-reference-operation",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("path", navigation.get("path").unwrap().clone()),
            ("operation", operation.get("id").unwrap().clone()),
        ],
    ))
    .clone()
}

#[test]
fn authoring_reference_index_operand_reuses_typed_questions_and_descendant_navigation() {
    let mut session = open_reference_operands(
        "$rows: list<{ id: number, title: text }> = [{ id: 1, title: \"Row\" }], $position = 0",
        "",
    );
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let navigation = walk_reference(&mut session, &builder, &["$rows"]);
    let operand = reference_operation(&mut session, &builder, &navigation, "index", None, false);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("number")));
    assert_eq!(operand.get("draft"), builder.get("draft"));
    let operand = builder_answer(&mut session, &operand, "$position", None);
    let navigation = builder_references(&mut session, &operand, Json::Array(Vec::new()));
    assert_eq!(navigation.get("current").unwrap().get("label"), Some(&text("$rows[$position]")));
    assert_eq!(navigation.get("usable"), Some(&Json::Bool(false)));
    let path = reference_path(&navigation, "$rows[$position].title");
    let leaf = builder_references(&mut session, &operand, path.clone());
    assert_eq!(leaf.get("current").unwrap().get("writable"), Some(&text("text")));
    let complete = result(&use_reference(&mut session, &operand, path)).clone();
    assert_eq!(complete.get("question"), Some(&Json::Null));
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = result(&call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", complete.get("builder").unwrap().clone())],
    ))
    .clone();
    assert!(source(preview.get("snapshot").unwrap(), "pages/home.dsn").contains("$rows[$position].title"));
}

#[test]
fn authoring_reference_map_index_uses_literal_text_without_source_parsing() {
    let mut session = open_reference_operands("$labels: map<text> = { home: \"Map\" }", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let navigation = walk_reference(&mut session, &builder, &["$labels"]);
    let operand = reference_operation(&mut session, &builder, &navigation, "index", None, false);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("text")));
    let operand = builder_answer(&mut session, &operand, "<text>", Some("home"));
    let navigation = builder_references(&mut session, &operand, Json::Array(Vec::new()));
    assert_eq!(navigation.get("current").unwrap().get("label"), Some(&text("$labels[\"home\"]")));
    assert_eq!(navigation.get("usable"), Some(&Json::Bool(true)));
    assert_eq!(
        result(&use_reference(&mut session, &operand, Json::Array(Vec::new()))).get("question"),
        Some(&Json::Null)
    );
}

#[test]
fn authoring_reference_selector_accepts_none_and_keeps_terminal_members() {
    let mut session =
        open_reference_operands("$rows: list<{ key: text?, title: text }> = [{ title: \"Row\" }]", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let navigation = walk_reference(&mut session, &builder, &["$rows"]);
    let operand = reference_operation(&mut session, &builder, &navigation, "select", Some("key"), false);
    let operand = builder_answer(&mut session, &operand, "none", None);
    let navigation = builder_references(&mut session, &operand, Json::Array(Vec::new()));
    let path = reference_path(&navigation, "$rows[key: none].title");
    let complete = result(&use_reference(&mut session, &operand, path)).clone();
    assert_eq!(complete.get("question"), Some(&Json::Null));
}

#[test]
fn authoring_reference_tree_selector_uses_the_shared_named_children_shape() {
    let mut session = open_reference_operands(
        "$root: Node = { key: \"root\", title: \"Root\", children: [] }",
        "type Children = list<Node>?\ntype Node\n  key: text\n  title: text\n  children: Children\n",
    );
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let navigation = walk_reference(&mut session, &builder, &["$root"]);
    let operand = reference_operation(&mut session, &builder, &navigation, "select", Some("key"), true);
    let operand = builder_answer(&mut session, &operand, "<text>", Some("chosen"));
    let navigation = builder_references(&mut session, &operand, Json::Array(Vec::new()));
    let path = reference_path(&navigation, "$root[tree key: \"chosen\"].title");
    assert_eq!(result(&use_reference(&mut session, &operand, path)).get("question"), Some(&Json::Null));
}

#[test]
fn authoring_reference_operand_keeps_the_outer_branch_presence_facts() {
    let mut session = open_reference_operands(
        "$rows: list<{ title: text }> = [{ title: \"Row\" }], $position: number?",
        "",
    );
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "conditional", None);
    let builder = builder_answer(&mut session, &builder, "$position", None);
    let navigation = walk_reference(&mut session, &builder, &["$rows"]);
    let operand = reference_operation(&mut session, &builder, &navigation, "index", None, false);
    let operand = builder_answer(&mut session, &operand, "$position", None);
    let navigation = builder_references(&mut session, &operand, Json::Array(Vec::new()));
    let path = reference_path(&navigation, "$rows[$position].title");
    let builder = result(&use_reference(&mut session, &operand, path)).clone();
    let builder = builder_answer(&mut session, &builder, "<text>", Some("No row"));
    assert_eq!(builder.get("question"), Some(&Json::Null));
}

#[test]
fn authoring_reference_operand_tokens_are_fresh_and_failed_answers_preserve_state() {
    let mut session = open_reference_operands("$rows: list<text> = [\"Row\"], $position = 0", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let navigation = walk_reference(&mut session, &builder, &["$rows"]);
    let operand = reference_operation(&mut session, &builder, &navigation, "index", None, false);
    assert_eq!(code(&use_reference(&mut session, &builder, Json::Array(Vec::new()))), "unknown-builder");
    let rejected = call(
        &mut session,
        "builder-answer",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", operand.get("builder").unwrap().clone()),
            ("choice", text("not-offered")),
        ],
    );
    assert_eq!(code(&rejected), "invalid-input");
    let operand = builder_answer(&mut session, &operand, "$position", None);
    let navigation = builder_references(&mut session, &operand, Json::Array(Vec::new()));
    assert_eq!(navigation.get("usable"), Some(&Json::Bool(true)));
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
}

fn reference_back(session: &mut Session, builder: &Json) -> Json {
    let revision = session.revision().unwrap();
    result(&call(
        session,
        "builder-reference-back",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("path", Json::Array(Vec::new())),
        ],
    ))
    .clone()
}

#[test]
fn authoring_reference_nested_operands_back_and_cancel_preserve_the_main_draft() {
    let mut session = open_reference_operands(
        "$rows: list<{ key: text, title: text }> = [{ key: \"chosen\", title: \"Row\" }], $positions: list<text> = [\"chosen\"], $position = 0",
        "",
    );
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let navigation = walk_reference(&mut session, &builder, &["$rows"]);
    let selector = reference_operation(&mut session, &builder, &navigation, "select", Some("key"), false);
    let navigation = walk_reference(&mut session, &selector, &["$positions"]);
    let index = reference_operation(&mut session, &selector, &navigation, "index", None, false);
    let index = builder_answer(&mut session, &index, "$position", None);
    let selector = result(&use_reference(&mut session, &index, Json::Array(Vec::new()))).clone();
    let navigation = builder_references(&mut session, &selector, Json::Array(Vec::new()));
    assert_eq!(
        navigation.get("current").unwrap().get("label"),
        Some(&text("$rows[key: $positions[$position]]"))
    );
    let path = reference_path(&navigation, "$rows[key: $positions[$position]].title");
    let complete = result(&use_reference(&mut session, &selector, path)).clone();
    assert_eq!(complete.get("question"), Some(&Json::Null));

    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let draft = builder.get("draft").unwrap().clone();
    let navigation = walk_reference(&mut session, &builder, &["$positions"]);
    let index = reference_operation(&mut session, &builder, &navigation, "index", None, false);
    let back = reference_back(&mut session, &index);
    let navigation = builder_references(&mut session, &back, Json::Array(Vec::new()));
    assert_eq!(navigation.get("current").unwrap().get("label"), Some(&text("$positions")));
    assert_eq!(back.get("draft"), Some(&draft));
    assert_eq!(code(&use_reference(&mut session, &index, Json::Array(Vec::new()))), "unknown-builder");
    let index = reference_operation(&mut session, &back, &navigation, "index", None, false);
    let index = builder_answer(&mut session, &index, "$position", None);
    let back = reference_back(&mut session, &index);
    let navigation = builder_references(&mut session, &back, Json::Array(Vec::new()));
    assert_eq!(navigation.get("current").unwrap().get("label"), Some(&text("$positions")));
    let index = reference_operation(&mut session, &back, &navigation, "index", None, false);
    let cancelled = result(&call(
        &mut session,
        "builder-reference-cancel",
        vec![("expected_revision", text(&revision)), ("builder", index.get("builder").unwrap().clone())],
    ))
    .clone();
    assert_eq!(cancelled.get("draft"), Some(&draft));
    assert_eq!(cancelled.get("navigation"), Some(&Json::Null));
    assert_eq!(code(&use_reference(&mut session, &index, Json::Array(Vec::new()))), "unknown-builder");
    assert_eq!(
        builder_answer(&mut session, &cancelled, "<text>", Some("Resumed")).get("question"),
        Some(&Json::Null)
    );
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
}

#[test]
fn authoring_reference_selector_conditional_preserves_overlap_in_nested_holes() {
    let mut session = open_reference_operands(
        "$rows: list<{ key: number, title: text }> = [{ key: 1, title: \"Row\" }], $wide: Wide = 1, $flag = false",
        "type Wide = number | text\n",
    );
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let navigation = walk_reference(&mut session, &builder, &["$rows"]);
    let operand = reference_operation(&mut session, &builder, &navigation, "select", Some("key"), false);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("any")));
    let operand = builder_answer(&mut session, &operand, "conditional", None);
    let operand = builder_answer(&mut session, &operand, "$flag", None);
    let operand = builder_answer(&mut session, &operand, "$wide", None);
    let operand = builder_answer(&mut session, &operand, "<number>", Some("2"));
    let navigation = builder_references(&mut session, &operand, Json::Array(Vec::new()));
    let Json::String(label) = navigation.get("current").unwrap().get("label").unwrap() else {
        panic!("no prefix label")
    };
    assert!(label.contains("$wide"), "{label}");
    let path = reference_path(&navigation, &format!("{label}.title"));
    assert_eq!(result(&use_reference(&mut session, &operand, path)).get("question"), Some(&Json::Null));
}

#[test]
fn authoring_reference_operation_bounds_the_combined_outer_receiver_and_operand() {
    let mut session = open_reference_operands(
        "$branch: Branch = { items: [\"Row\"] }, $flag = false",
        "type Branch\n  items: list<text>\n  next: Branch?\n",
    );
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "conditional", None);
    let builder = builder_answer(&mut session, &builder, "$flag", None);
    let mut navigation = walk_reference(&mut session, &builder, &["$branch"]);
    let mut label = "$branch".to_string();
    for _ in 0..crate::syntax::lexer::MAX_NESTING - 3 {
        label.push_str(".next");
        let path = reference_path(&navigation, &label);
        navigation = builder_references(&mut session, &builder, path);
    }
    label.push_str(".items");
    let path = reference_path(&navigation, &label);
    let navigation = builder_references(&mut session, &builder, path);
    let Json::Array(operations) = navigation.get("operations").unwrap() else { panic!("no operations") };
    let index = operations.iter().find(|operation| operation.get("kind") == Some(&text("index"))).unwrap();
    let rejected = call(
        &mut session,
        "builder-reference-operation",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("path", navigation.get("path").unwrap().clone()),
            ("operation", index.get("id").unwrap().clone()),
        ],
    );
    assert_eq!(code(&rejected), "command-refused", "{rejected:#?}");
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let builder = builder_answer(&mut session, &builder, "<text>", Some("Within bounds"));
    let builder = builder_answer(&mut session, &builder, "<text>", Some("Else"));
    assert_eq!(builder.get("question"), Some(&Json::Null));
}

fn begin_call_operation(session: &mut Session, builder: &Json, navigation: &Json, target: &str) -> Json {
    let Some(Json::Array(operations)) = navigation.get("operations") else {
        panic!("no operation catalog: {navigation:#?}")
    };
    let operation = operations.iter().find(|op| {
        op.get("kind") == Some(&text("call"))
            && matches!(op.get("label"), Some(Json::String(s)) if s.starts_with(&format!("call {target}(")))
    }).unwrap_or_else(|| panic!("no call for {target}: {operations:#?}"));
    let revision = session.revision().unwrap();
    result(&call(
        session,
        "builder-reference-operation",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("path", navigation.get("path").unwrap().clone()),
            ("operation", operation.get("id").unwrap().clone()),
        ],
    ))
    .clone()
}

fn finish_call_preview(session: &mut Session, builder: &Json) -> Json {
    let revision = session.revision().unwrap();
    result(&call(
        session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", builder.get("builder").unwrap().clone())],
    ))
    .clone()
}

#[test]
fn authoring_parameterized_readout_arguments_return_a_pure_typed_browser() {
    let mut session = open_reference_operands("$label = \"Title\"", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@geometry.position.x");
    let nav = walk_reference(&mut session, &builder, &["self"]);
    let operand = begin_call_operation(&mut session, &builder, &nav, "self.geometry.space.bounds");
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("desen::SpaceRef")));
    assert_eq!(operand.get("draft"), builder.get("draft"));
    let operand = builder_answer(&mut session, &operand, "local", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("self.geometry.space.bounds(local)")));
    assert_eq!(nav.get("usable"), Some(&Json::Bool(false)));
    let path = reference_path(&nav, "self.geometry.space.bounds(local).width");
    let complete = result(&use_reference(&mut session, &operand, path)).clone();
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("geometry.position.x: self.geometry.space.bounds(local).width")
    );
}

#[test]
fn authoring_callable_payload_arguments_use_the_actual_handler_scope() {
    let mut session = Session::new();
    let page = "page home\n\nthing home\n  structure.screen: true\n  state.local: { $offset: length = 0 }\n  interaction.pointer.click: set $offset = 1\n";
    result(&call(
        &mut session,
        "open",
        vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(page))]))],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home@interaction.pointer.click");
    let builder = builder_answer(&mut session, &builder, "set $offset", None);
    let nav = walk_reference(&mut session, &builder, &["event"]);
    let operand = begin_call_operation(&mut session, &builder, &nav, "event.position");
    let operand = builder_answer(&mut session, &operand, "viewport", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    let path = reference_path(&nav, "event.position(viewport).x");
    let complete = result(&use_reference(&mut session, &operand, path)).clone();
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("set $offset = event.position(viewport).x")
    );
}

#[test]
fn authoring_builtin_call_arguments_reuse_literal_and_nested_reference_questions() {
    let mut session = open_reference_operands("$label = \"Title\"", "");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "upper");
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("text")));
    let operand = builder_answer(&mut session, &operand, "$label", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("upper($label)")));
    assert_eq!(nav.get("usable"), Some(&Json::Bool(true)));
    let complete = result(&use_reference(&mut session, &operand, Json::Array(vec![]))).clone();
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("content.text.value: upper($label)")
    );
}

#[test]
fn authoring_call_argument_pack_preserves_all_questions_and_fresh_tokens() {
    let mut session = open_reference_operands("$label = \"Title\"", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "replace");
    let first_token = operand.get("builder").unwrap().clone();
    let operand = builder_answer(&mut session, &operand, "$label", None);
    let operand = builder_answer(&mut session, &operand, "<text>", Some("it"));
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("text")));
    let revision = session.revision().unwrap();
    let stale = call(
        &mut session,
        "builder-reference-cancel",
        vec![("expected_revision", text(&revision)), ("builder", first_token)],
    );
    assert_eq!(code(&stale), "unknown-builder");
    let operand = builder_answer(&mut session, &operand, "<text>", Some("IT"));
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("replace($label, \"it\", \"IT\")")));
    let complete = result(&use_reference(&mut session, &operand, Json::Array(vec![]))).clone();
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("replace($label, \"it\", \"IT\")")
    );
}

#[test]
fn authoring_call_arguments_capture_distinct_parameter_types_and_readonly_results() {
    let mut session = open_reference_operands("$opacity = 0.5", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@appearance.border.color");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "alpha");
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("color")));
    let operand = builder_answer(&mut session, &operand, "<color>", Some("#336699"));
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("number")));
    let operand = builder_answer(&mut session, &operand, "$opacity", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("alpha(#336699, $opacity)")));
    assert_eq!(nav.get("current").unwrap().get("writable"), Some(&Json::Null));
    let complete = result(&use_reference(&mut session, &operand, Json::Array(vec![]))).clone();
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("appearance.border.color: alpha(#336699, $opacity)")
    );
}

#[test]
fn authoring_zero_argument_call_obeys_reactive_scope_and_completes_its_browser() {
    let mut session = Session::new();
    let page = PAGE.replace("  structure.screen: true", "  state.local: { $label = \"Start\" }\n  interaction.pointer.click: focus none\n  structure.screen: true");
    result(&call(
        &mut session,
        "open",
        vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))]))],
    ));
    reference_fixture_clean(&mut session);
    let reactive = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &reactive, Json::Array(vec![]));
    let Some(Json::Array(operations)) = nav.get("operations") else { panic!("no operations") };
    assert!(
        !operations
            .iter()
            .any(|op| matches!(op.get("label"), Some(Json::String(s)) if s.starts_with("call uid(")))
    );
    let action = builder_start(&mut session, "pages/home.dsn#home@interaction.pointer.click");
    let action = builder_answer(&mut session, &action, "set $label", None);
    let nav = builder_references(&mut session, &action, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &action, &nav, "uid");
    assert_eq!(operand.get("navigation").unwrap().get("kind"), Some(&text("browse")));
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("uid()")));
    assert_eq!(nav.get("current").unwrap().get("writable"), Some(&Json::Null));
    let complete = result(&use_reference(&mut session, &operand, Json::Array(vec![]))).clone();
    let preview = finish_call_preview(&mut session, &complete);
    assert!(source(preview.get("snapshot").unwrap(), "pages/home.dsn").contains("set $label = uid()"));
}

#[test]
fn authoring_generic_call_accepts_typed_list_and_retypes_the_next_argument() {
    let mut session = open_reference_operands("$labels: list<text> = [\"First\", \"Second\"]", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "index-of");
    let operand = builder_answer(&mut session, &operand, "$labels", None);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("text")));
    let operand = builder_answer(&mut session, &operand, "<text>", Some("Second"));
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("index-of($labels, \"Second\")")));
    assert_eq!(nav.get("current").unwrap().get("type"), Some(&text("number?")));
    assert_eq!(nav.get("current").unwrap().get("writable"), Some(&Json::Null));
}

#[test]
fn authoring_empty_list_does_not_lock_a_generic_argument_to_its_witness_type() {
    let mut session = open_reference_operands("$label = \"Title\"", "");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "index-of");
    let operand = builder_answer(&mut session, &operand, "[]", None);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("any")));
    let operand = builder_answer(&mut session, &operand, "<text>", Some("missing"));
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("index-of([], \"missing\")")));
    assert_eq!(nav.get("usable"), Some(&Json::Bool(true)));
    assert!(session.document().unwrap().same(&original));
}

#[test]
fn authoring_generic_count_builds_from_the_actual_collection_type() {
    let mut session = open_reference_operands("$labels: list<text> = [\"First\", \"Second\"]", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@geometry.position.x");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "count");
    let operand = builder_answer(&mut session, &operand, "$labels", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("count($labels)")));
    assert_eq!(nav.get("usable"), Some(&Json::Bool(true)));
    let complete = result(&use_reference(&mut session, &operand, Json::Array(vec![]))).clone();
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("geometry.position.x: count($labels)")
    );
}

#[test]
fn authoring_numeric_generic_call_regenerates_only_unanswered_unit_witnesses() {
    let mut session = open_reference_operands("$label = \"Title\"", "");
    for (kind, first, second, ty) in
        [("<duration>", "10ms", "3ms", "duration"), ("<angle>", "10deg", "3deg", "angle")]
    {
        let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
        let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
        let operand = begin_call_operation(&mut session, &builder, &nav, "mod");
        let operand = builder_answer(&mut session, &operand, kind, Some(first));
        assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text(ty)));
        let operand = builder_answer(&mut session, &operand, kind, Some(second));
        let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
        assert_eq!(nav.get("current").unwrap().get("label"), Some(&text(&format!("mod({first}, {second})"))));
        assert_eq!(nav.get("current").unwrap().get("type"), Some(&text(ty)));
        assert_eq!(nav.get("current").unwrap().get("writable"), Some(&Json::Null));
    }
}

#[test]
fn authoring_generic_list_constructor_preserves_its_free_element_question() {
    let mut session = open_reference_operands("$label = \"Title\"", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@geometry.position.x");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "index-of");
    let operand = builder_answer(&mut session, &operand, "list", None);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("any")));
    let operand = builder_answer(&mut session, &operand, "<text>", Some("First"));
    let operand = builder_answer(&mut session, &operand, "finish", None);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("text")));
    let operand = builder_answer(&mut session, &operand, "<text>", Some("First"));
    let complete = result(&use_reference(&mut session, &operand, Json::Array(vec![]))).clone();
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("index-of([\"First\"], \"First\")")
    );
}

#[test]
fn authoring_generic_call_retypes_inner_conditional_holes_without_rewriting_answers() {
    let mut session = open_reference_operands("$enabled = true", "");
    let original = session.document().unwrap().clone();
    for (kind, first, other, second, ty) in
        [("<duration>", "10ms", "20ms", "3ms", "duration"), ("<angle>", "10deg", "20deg", "3deg", "angle")]
    {
        let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
        let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
        let operand = begin_call_operation(&mut session, &builder, &nav, "mod");
        let operand = builder_answer(&mut session, &operand, "conditional", None);
        let operand = builder_answer(&mut session, &operand, "$enabled", None);
        let operand = builder_answer(&mut session, &operand, kind, Some(first));
        assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text(ty)));
        let operand = builder_answer(&mut session, &operand, kind, Some(other));
        assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text(ty)));
        let operand = builder_answer(&mut session, &operand, kind, Some(second));
        let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
        assert_eq!(
            nav.get("current").unwrap().get("label"),
            Some(&text(&format!("mod($enabled ? {first} : {other}, {second})")))
        );
        assert_eq!(nav.get("current").unwrap().get("type"), Some(&text(ty)));
        assert!(session.document().unwrap().same(&original));
    }
}

#[test]
fn authoring_generic_inner_holes_keep_presence_narrowing_and_rejected_answer_state() {
    let mut session = open_reference_operands("$period: duration? = 10ms", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "mod");
    let operand = builder_answer(&mut session, &operand, "conditional", None);
    let operand = builder_answer(&mut session, &operand, "$period", None);
    let operand = builder_answer(&mut session, &operand, "$period", None);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("duration")));
    let rejected = call(
        &mut session,
        "builder-answer",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", operand.get("builder").unwrap().clone()),
            ("choice", text("not-offered")),
        ],
    );
    assert_eq!(code(&rejected), "invalid-input");
    let operand = builder_answer(&mut session, &operand, "<duration>", Some("20ms"));
    let operand = builder_answer(&mut session, &operand, "<duration>", Some("3ms"));
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("mod($period ? $period : 20ms, 3ms)")));
    assert_eq!(nav.get("current").unwrap().get("writable"), Some(&Json::Null));
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
}

#[test]
fn authoring_generic_collection_calls_retype_nested_literal_holes() {
    let mut session = open_reference_operands("$enabled = true", "");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "min");
    let operand = builder_answer(&mut session, &operand, "list", None);
    let operand = builder_answer(&mut session, &operand, "conditional", None);
    let operand = builder_answer(&mut session, &operand, "$enabled", None);
    let operand = builder_answer(&mut session, &operand, "<duration>", Some("10ms"));
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("duration")));
    let operand = builder_answer(&mut session, &operand, "<duration>", Some("20ms"));
    let operand = builder_answer(&mut session, &operand, "finish", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("min([$enabled ? 10ms : 20ms])")));
    assert_eq!(nav.get("current").unwrap().get("type"), Some(&text("duration?")));
    assert_eq!(nav.get("current").unwrap().get("writable"), Some(&Json::Null));
    assert!(session.document().unwrap().same(&original));
}

fn add_call_argument(session: &mut Session, builder: &Json, navigation: &Json) -> Json {
    let Some(Json::Array(operations)) = navigation.get("operations") else { panic!("no operations") };
    let operation = operations.iter().find(|operation| {
        operation.get("kind") == Some(&text("call"))
            && matches!(operation.get("label"), Some(Json::String(label)) if label.starts_with("add argument"))
    }).unwrap_or_else(|| panic!("add argument not offered: {operations:#?}"));
    let revision = session.revision().unwrap();
    result(&call(
        session,
        "builder-reference-operation",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("path", navigation.get("path").unwrap().clone()),
            ("operation", operation.get("id").unwrap().clone()),
        ],
    ))
    .clone()
}

fn has_argument_extension(navigation: &Json) -> bool {
    let Some(Json::Array(operations)) = navigation.get("operations") else { panic!("no operations") };
    operations.iter().any(|operation| matches!(operation.get("label"), Some(Json::String(label)) if label.starts_with("add argument")))
}

#[test]
fn authoring_optional_call_arguments_extend_a_completed_prefix_without_filling_defaults() {
    let mut session = open_reference_operands("$label = \"Title\"", "");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@geometry.position.x");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "round");
    let operand = builder_answer(&mut session, &operand, "<number>", Some("7.5"));
    assert_eq!(operand.get("navigation").unwrap().get("kind"), Some(&text("browse")));
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("round(7.5)")));
    let operand = add_call_argument(&mut session, &operand, &nav);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("number?")));
    let revision = session.revision().unwrap();
    let unfinished = call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", operand.get("builder").unwrap().clone())],
    );
    assert_eq!(code(&unfinished), "command-refused");
    let operand = builder_answer(&mut session, &operand, "<number>", Some("2"));
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("round(7.5, 2)")));
    assert!(!has_argument_extension(&nav));
    let complete = result(&use_reference(&mut session, &operand, Json::Array(vec![]))).clone();
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("geometry.position.x: round(7.5, 2)")
    );
}

#[test]
fn authoring_variadic_call_arguments_extend_repeatedly_with_actual_overload_guards() {
    let mut session = open_reference_operands(
        "$first: list<text> = [\"One\"], $second: list<text> = [\"Two\"], $third: list<text> = [\"Three\"], $fourth: list<text> = [\"Four\"], $numbers: list<number> = [1, 2]",
        "",
    );
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "concat");
    let operand = builder_answer(&mut session, &operand, "$first", None);
    let operand = builder_answer(&mut session, &operand, "$second", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    let old_token = operand.get("builder").unwrap().clone();
    let operand = add_call_argument(&mut session, &operand, &nav);
    let stale = call(
        &mut session,
        "builder-reference-cancel",
        vec![("expected_revision", text(&revision)), ("builder", old_token)],
    );
    assert_eq!(code(&stale), "unknown-builder");
    let operand = builder_answer(&mut session, &operand, "$third", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    let operand = add_call_argument(&mut session, &operand, &nav);
    let operand = builder_answer(&mut session, &operand, "$fourth", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(
        nav.get("current").unwrap().get("label"),
        Some(&text("concat($first, $second, $third, $fourth)"))
    );
    assert_eq!(nav.get("current").unwrap().get("type"), Some(&text("list<text>")));
    assert_eq!(nav.get("current").unwrap().get("writable"), Some(&Json::Null));
    assert!(session.document().unwrap().same(&original));
    let previous = reference_back(&mut session, &operand);
    let previous_nav = builder_references(&mut session, &previous, Json::Array(vec![]));
    assert_eq!(
        previous_nav.get("current").unwrap().get("label"),
        Some(&text("concat($first, $second, $third)"))
    );
    let initial = reference_back(&mut session, &previous);
    let initial_nav = builder_references(&mut session, &initial, Json::Array(vec![]));
    assert_eq!(initial_nav.get("current").unwrap().get("label"), Some(&text("concat($first, $second)")));
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "min");
    let operand = builder_answer(&mut session, &operand, "$numbers", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert!(!has_argument_extension(&nav), "a list answer cannot join the scalar variadic form");
}

#[test]
fn authoring_optional_call_positions_remain_explicit_before_later_arguments() {
    let mut session = open_reference_operands("$amount = 100", "");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(vec![]));
    let operand = begin_call_operation(&mut session, &builder, &nav, "format-number");
    let operand = builder_answer(&mut session, &operand, "$amount", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("format-number($amount)")));
    let operand = add_call_argument(&mut session, &operand, &nav);
    let operand = builder_answer(&mut session, &operand, "none", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("format-number($amount, none)")));
    let operand = add_call_argument(&mut session, &operand, &nav);
    let operand = builder_answer(&mut session, &operand, "percent", None);
    let nav = builder_references(&mut session, &operand, Json::Array(vec![]));
    assert_eq!(
        nav.get("current").unwrap().get("label"),
        Some(&text("format-number($amount, none, percent)"))
    );
    assert!(!has_argument_extension(&nav));
    let complete = result(&use_reference(&mut session, &operand, Json::Array(vec![]))).clone();
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("format-number($amount, none, percent)")
    );
}

fn begin_callback_call(session: &mut Session, builder: &Json, navigation: &Json, target: &str) -> Json {
    let Some(Json::Array(operations)) = navigation.get("operations") else { panic!("no operations") };
    let operation = operations
        .iter()
        .find(|op| {
            matches!(op.get("label"), Some(Json::String(label))
                if label.starts_with(&format!("call {target}(")) && label.contains(" -> "))
        })
        .unwrap_or_else(|| panic!("callback call {target} is not offered"));
    let revision = session.revision().unwrap();
    result(&call(
        session,
        "builder-reference-operation",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("path", navigation.get("path").unwrap().clone()),
            ("operation", operation.get("id").unwrap().clone()),
        ],
    ))
    .clone()
}

fn begin_json_callback(session: &mut Session, builder: &Json, target: &str) -> Json {
    let nav = builder_references(session, builder, Json::Array(Vec::new()));
    let outer = begin_call_operation(session, builder, &nav, "format-json");
    let nav = builder_references(session, &outer, Json::Array(Vec::new()));
    begin_callback_call(session, &outer, &nav, target)
}

fn finish_json_callback(session: &mut Session, callback: &Json) -> Json {
    let outer = result(&use_reference(session, callback, Json::Array(Vec::new()))).clone();
    result(&use_reference(session, &outer, Json::Array(Vec::new()))).clone()
}

fn builder_choice_labels(builder: &Json) -> Vec<String> {
    let Some(Json::Array(choices)) = builder.get("question").unwrap().get("choices") else {
        panic!("no question choices")
    };
    choices
        .iter()
        .map(|choice| match choice.get("label") {
            Some(Json::String(label)) => label.clone(),
            _ => panic!("no choice label"),
        })
        .collect()
}

#[test]
fn authoring_lambda_map_infers_its_result_from_the_answered_body() {
    let mut session = open_reference_operands("$values: list<number> = [1, 2]", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "map");
    let operand = builder_answer(&mut session, &operand, "$values", None);
    assert!(!builder_choice_labels(&operand).iter().any(|label| label == "none"));
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    assert_eq!(body.get("question").unwrap().get("expected"), Some(&text("any")));
    let body = builder_answer(&mut session, &body, "<text>", Some("Mapped"));
    let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("type"), Some(&text("list<text>")));
    let complete = finish_json_callback(&mut session, &body);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("format-json(map($values, $x1 -> \"Mapped\"))")
    );
}

#[test]
fn authoring_lambda_parameters_use_only_the_visible_lexical_names() {
    let mut session = Session::new();
    let page = PAGE.replace(
        "  structure.screen: true",
        "  state.local: { $values: list<number> = [1, 2], $x1 = 0, $i2 = 0 }\n  structure.screen: true",
    ) + "\n  thing unrelated\n    state.local: { $x3 = 0 }\n";
    result(&call(
        &mut session,
        "open",
        vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))]))],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "filter");
    let operand = builder_answer(&mut session, &operand, "$values", None);
    let body = builder_answer(&mut session, &operand, "lambda ($x3, $i3)", None);
    assert_eq!(body.get("question").unwrap().get("expected"), Some(&text("boolean")));
    assert!(!builder_choice_labels(&body).iter().any(|label| label == "<text>"));
    let body = builder_answer(&mut session, &body, "== (number)", None);
    let body = builder_answer(&mut session, &body, "$i3", None);
    let body = builder_answer(&mut session, &body, "<number>", Some("1"));
    let complete = finish_json_callback(&mut session, &body);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("filter($values, ($x3, $i3) -> $i3 == 1)")
    );
}

#[test]
fn authoring_lambda_sort_keeps_scalar_alternatives_and_prefilled_callbacks() {
    let mut session = open_reference_operands("$numbers: list<number> = [2, 1]", "");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "sort");
    let operand = builder_answer(&mut session, &operand, "$numbers", None);
    let labels = builder_choice_labels(&operand);
    assert!(labels.iter().any(|label| label == "descending"));
    assert!(labels.iter().any(|label| label == "lambda $x1"), "callback alternative missing");
    let scalar = builder_answer(&mut session, &operand, "descending", None);
    let complete = finish_json_callback(&mut session, &scalar);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn").contains("sort($numbers, descending)")
    );

    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "sort");
    let operand = builder_answer(&mut session, &operand, "$numbers", None);
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    assert_eq!(body.get("question").unwrap().get("expected"), Some(&text("any")));
    let body = builder_answer(&mut session, &body, "$x1", None);
    let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
    assert!(has_argument_extension(&nav));
    let order = add_call_argument(&mut session, &body, &nav);
    let order = builder_answer(&mut session, &order, "descending", None);
    let back = reference_back(&mut session, &order);
    let nav = builder_references(&mut session, &back, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("sort($numbers, $x1 -> $x1)")));
    let order = add_call_argument(&mut session, &back, &nav);
    let order = builder_answer(&mut session, &order, "descending", None);
    let complete = finish_json_callback(&mut session, &order);
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("sort($numbers, $x1 -> $x1, descending)")
    );
}

#[test]
fn authoring_lambda_numeric_body_rejects_text_and_keeps_failed_answer_tokens() {
    let mut session = open_reference_operands("$rows: list<{ n: number }> = [{ n: 1 }]", "");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@geometry.position.x");
    let nav = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    let operand = begin_callback_call(&mut session, &builder, &nav, "sum");
    let operand = builder_answer(&mut session, &operand, "$rows", None);
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    assert_eq!(body.get("question").unwrap().get("expected"), Some(&text("any")));
    assert!(!builder_choice_labels(&body).iter().any(|label| label == "<text>"));
    let revision = session.revision().unwrap();
    let rejected = call(
        &mut session,
        "builder-answer",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", body.get("builder").unwrap().clone()),
            ("choice", text("not-offered")),
        ],
    );
    assert_eq!(code(&rejected), "invalid-input");
    let nav = walk_reference(&mut session, &body, &["$x1"]);
    let path = reference_path(&nav, "$x1.n");
    let ready = result(&use_reference(&mut session, &body, path)).clone();
    let complete = result(&use_reference(&mut session, &ready, Json::Array(Vec::new()))).clone();
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("geometry.position.x: sum($rows, $x1 -> $x1.n)")
    );
}

#[test]
fn authoring_state_initializers_keep_earlier_cells_and_callback_parameters_visible() {
    let mut session = open_reference_operands("$values: list<number> = [1, 2], $offset = 3", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home@state.local");
    let initial = builder_answer(&mut session, &builder, "add number state", None);
    let labels = builder_choice_labels(&initial);
    assert!(labels.iter().any(|label| label == "$offset"), "earlier cell missing: {labels:?}");
    assert!(!labels.iter().any(|label| label == "$state1"), "a cell cannot read its own initializer");
    let nav = builder_references(&mut session, &initial, Json::Array(Vec::new()));
    let operand = begin_callback_call(&mut session, &initial, &nav, "sum");
    let operand = builder_answer(&mut session, &operand, "$values", None);
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    let labels = builder_choice_labels(&body);
    assert!(labels.iter().any(|label| label == "$x1"), "callback parameter missing: {labels:?}");
    assert!(labels.iter().any(|label| label == "$offset"));
    assert!(!labels.iter().any(|label| label == "$state1"));
    let body = builder_answer(&mut session, &body, "$x1", None);
    let ready = result(&use_reference(&mut session, &body, Json::Array(Vec::new()))).clone();
    let complete = builder_answer(&mut session, &ready, "finish", None);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("$state1: number = sum($values, $x1 -> $x1)")
    );
}

#[test]
fn authoring_constant_examples_keep_pure_calls_without_callback_witnesses() {
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![(
            "templates/card.dsn",
            text(
                "thing card\n  structure.template: true\n  structure.parameters: { $amount: number = 0 }\n  structure.example: {}\n",
            ),
        )],
    ));
    reference_fixture_clean(&mut session);
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "templates/card.dsn#card@structure.example");
    let builder = builder_answer(&mut session, &builder, "record", None);
    let builder = builder_answer(&mut session, &builder, "add field amount", None);
    let nav = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    let Some(Json::Array(operations)) = nav.get("operations") else { panic!("no operations") };
    let labels: Vec<_> = operations
        .iter()
        .filter_map(|op| match op.get("label") {
            Some(Json::String(label)) => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        labels.iter().any(|label| label.starts_with("call round(")),
        "pure constant call missing: {labels:?}"
    );
    for name in ["map", "group-by", "uid", "now"] {
        assert!(
            !labels.iter().any(|label| label.starts_with(&format!("call {name}("))),
            "nonconstant call offered: {name}"
        );
    }
    let operand = begin_call_operation(&mut session, &builder, &nav, "round");
    let operand = builder_answer(&mut session, &operand, "<number>", Some("2.5"));
    let nav = builder_references(&mut session, &operand, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("round(2.5)")));
    let field = result(&use_reference(&mut session, &operand, Json::Array(Vec::new()))).clone();
    let complete = builder_answer(&mut session, &field, "finish", None);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "templates/card.dsn")
            .contains("structure.example: { amount: round(2.5) }")
    );
}

#[test]
fn authoring_generic_callback_bodies_offer_explicit_numeric_operands() {
    let mut session = open_reference_operands("$values: list<number> = [1, 2], $offset = 3", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "map");
    let operand = builder_answer(&mut session, &operand, "$values", None);
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    assert_eq!(body.get("question").unwrap().get("expected"), Some(&text("any")));
    let body = builder_answer(&mut session, &body, "+ (number)", None);
    assert_eq!(body.get("question").unwrap().get("expected"), Some(&text("number")));
    let body = builder_answer(&mut session, &body, "$x1", None);
    let body = builder_answer(&mut session, &body, "$offset", None);
    let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("type"), Some(&text("list<number>")));
    let complete = finish_json_callback(&mut session, &body);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("format-json(map($values, $x1 -> $x1 + $offset))")
    );
}

#[test]
fn authoring_tree_callbacks_start_from_visible_root_witnesses_without_binding_public_types() {
    let mut session = open_reference_operands(
        "$root: { children: list<{ value: number, children: list<any> }> } = { children: [] }",
        "",
    );
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "tree-map");
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("any")));
    let operand = builder_answer(&mut session, &operand, "$root", None);
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    let body = builder_answer(&mut session, &body, "$x1", None);
    let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("tree-map($root, $x1 -> $x1)")));
    let complete = finish_json_callback(&mut session, &body);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("format-json(tree-map($root, $x1 -> $x1))")
    );
}

#[test]
fn authoring_literal_static_rows_use_native_contexts_without_expression_choices() {
    let mut session = Session::new();
    let page = PAGE
        .replace("  structure.screen: true", "  structure.screen: true\n  navigation.route: \"/before\"")
        + "\nthing sketch\n  structure.screen: false\n  geometry.size.width: 100\n  geometry.size.height: 100\n";
    result(&call(
        &mut session,
        "open",
        vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))]))],
    ));
    reference_fixture_clean(&mut session);
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home@navigation.route");
    assert!(!builder_choice_labels(&builder).iter().any(|label| label == "conditional"));
    let nav = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    assert_eq!(nav.get("operations"), Some(&Json::Array(Vec::new())));
    let complete = builder_answer(&mut session, &builder, "<text>", Some("/after"));
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn").contains("navigation.route: \"/after\"")
    );
    let builder = builder_start(&mut session, "pages/home.dsn#sketch@structure.screen");
    let complete = builder_answer(&mut session, &builder, "true", None);
    let preview = finish_call_preview(&mut session, &complete);
    let source = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    let (_, sketch) = source.split_once("\nthing sketch\n").expect("the edited root is present");
    assert!(sketch.lines().any(|line| line == "  structure.screen: true"), "{source}");
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
}

#[test]
fn authoring_tree_root_choices_reject_optional_values_without_changing_the_draft() {
    let mut session = open_reference_operands(
        "$good: { children: list<{ value: number, children: list<any> }> } = { children: [] }, $maybe: { children: list<{ value: number, children: list<any> }> }?",
        "",
    );
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "tree-map");
    let labels = builder_choice_labels(&operand);
    assert!(!labels.iter().any(|label| label == "$maybe"), "optional root offered: {labels:?}");
    assert!(labels.iter().any(|label| label == "$good"), "present root missing: {labels:?}");
    let operand = builder_answer(&mut session, &operand, "$good", None);
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    let body = builder_answer(&mut session, &body, "$x1", None);
    let complete = finish_json_callback(&mut session, &body);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("format-json(tree-map($good, $x1 -> $x1))")
    );
}

#[test]
fn authoring_tree_insert_constructs_multiple_root_arguments_without_private_types() {
    let mut session = open_reference_operands(
        "$root: { children: list<{ value: number, children: list<any> }> } = { children: [] }, $node: { value: number, children: list<any> } = { value: 7, children: [] }",
        "",
    );
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    let outer = begin_call_operation(&mut session, &builder, &nav, "format-json");
    let nav = builder_references(&mut session, &outer, Json::Array(Vec::new()));
    let operand = begin_call_operation(&mut session, &outer, &nav, "tree-insert");
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("any")));
    let operand = builder_answer(&mut session, &operand, "$root", None);
    let operand = builder_answer(&mut session, &operand, "$node", None);
    let complete = finish_json_callback(&mut session, &operand);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("format-json(tree-insert($root, $node))")
    );
}

#[test]
fn authoring_tree_insert_preserves_named_nodes_after_the_actual_root_answer() {
    let mut session = open_reference_operands(
        "$root: Root = { children: [] }, $node: Node = { value: 7, children: [] }, $wrong: { title: text } = { title: \"Wrong\" }",
        "type Node\n  value: number\n  children: list<any>\n\ntype Root\n  children: list<Node>\n",
    );
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    let outer = begin_call_operation(&mut session, &builder, &nav, "format-json");
    let nav = builder_references(&mut session, &outer, Json::Array(Vec::new()));
    let operand = begin_call_operation(&mut session, &outer, &nav, "tree-insert");
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("any")));
    let operand = builder_answer(&mut session, &operand, "$root", None);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("Node")));
    assert!(!builder_choice_labels(&operand).iter().any(|label| label == "$wrong"));
    let operand = builder_answer(&mut session, &operand, "$node", None);
    let complete = finish_json_callback(&mut session, &operand);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("format-json(tree-insert($root, $node))")
    );
}

#[test]
fn authoring_tree_insert_accepts_visible_width_subtypes_through_the_native_matcher() {
    let mut session = open_reference_operands(
        "$root: Root = { children: [] }, $rich: RichNode = { value: 7, children: [], label: \"Extra\" }, $native: Root = tree-insert($root, $rich)",
        "type Node\n  value: number\n  children: list<any>\n\ntype RichNode\n  value: number\n  children: list<any>\n  label: text\n\ntype Root\n  children: list<Node>\n",
    );
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let nav = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    let outer = begin_call_operation(&mut session, &builder, &nav, "format-json");
    let nav = builder_references(&mut session, &outer, Json::Array(Vec::new()));
    let operand = begin_call_operation(&mut session, &outer, &nav, "tree-insert");
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("any")));
    let operand = builder_answer(&mut session, &operand, "$root", None);
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("Node")));
    let operand = builder_answer(&mut session, &operand, "$rich", None);
    let complete = finish_json_callback(&mut session, &operand);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("format-json(tree-insert($root, $rich))")
    );
}

#[test]
fn authoring_any_lambda_negation_uses_the_explicit_operand_type() {
    for (ty, value) in
        [("number", "1"), ("length", "1"), ("duration", "1ms"), ("angle", "1deg"), ("desen::Flex", "1fr")]
    {
        let mut session = open_reference_operands(&format!("$values: list<{ty}> = [{value}]"), "");
        let original = session.document().unwrap().clone();
        let revision = session.revision().unwrap();
        let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
        let operand = begin_json_callback(&mut session, &builder, "map");
        let operand = builder_answer(&mut session, &operand, "$values", None);
        let body = builder_answer(&mut session, &operand, "lambda $x1", None);
        assert_eq!(body.get("question").unwrap().get("expected"), Some(&text("any")));
        let body = builder_answer(&mut session, &body, &format!("negate ({ty})"), None);
        assert_eq!(body.get("question").unwrap().get("expected"), Some(&text(ty)));
        let body = builder_answer(&mut session, &body, "$x1", None);
        let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
        assert_eq!(nav.get("current").unwrap().get("type"), Some(&text(&format!("list<{ty}>"))));
        let complete = finish_json_callback(&mut session, &body);
        assert!(session.document().unwrap().same(&original));
        assert_eq!(session.revision().unwrap(), revision);
        let preview = finish_call_preview(&mut session, &complete);
        assert!(
            source(preview.get("snapshot").unwrap(), "pages/home.dsn")
                .contains("format-json(map($values, $x1 -> -$x1))")
        );
    }
}

#[test]
fn authoring_any_lambda_not_has_a_boolean_operand() {
    let mut session = open_reference_operands("$flags: list<boolean> = [true, false]", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "map");
    let operand = builder_answer(&mut session, &operand, "$flags", None);
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    let body = builder_answer(&mut session, &body, "not", None);
    assert_eq!(body.get("question").unwrap().get("expected"), Some(&text("boolean")));
    let body = builder_answer(&mut session, &body, "$x1", None);
    let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("type"), Some(&text("list<boolean>")));
    let complete = finish_json_callback(&mut session, &body);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("format-json(map($flags, $x1 -> not $x1))")
    );
}

#[test]
fn authoring_any_lambda_equality_infers_boolean_after_real_answers() {
    for op in ["==", "!="] {
        let mut session = open_reference_operands("$values: list<number> = [1, 2], $offset = 3", "");
        let original = session.document().unwrap().clone();
        let revision = session.revision().unwrap();
        let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
        let operand = begin_json_callback(&mut session, &builder, "map");
        let operand = builder_answer(&mut session, &operand, "$values", None);
        let body = builder_answer(&mut session, &operand, "lambda $x1", None);
        let body = builder_answer(&mut session, &body, &format!("{op} (number)"), None);
        let body = builder_answer(&mut session, &body, "$x1", None);
        let body = builder_answer(&mut session, &body, "$offset", None);
        let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
        assert_eq!(nav.get("current").unwrap().get("type"), Some(&text("list<boolean>")));
        let complete = finish_json_callback(&mut session, &body);
        assert!(session.document().unwrap().same(&original));
        assert_eq!(session.revision().unwrap(), revision);
        let preview = finish_call_preview(&mut session, &complete);
        assert!(
            source(preview.get("snapshot").unwrap(), "pages/home.dsn")
                .contains(&format!("format-json(map($values, $x1 -> $x1 {op} $offset))"))
        );
    }
}

#[test]
fn authoring_any_lambda_boolean_binary_operands_keep_boolean_types() {
    for op in ["and", "or"] {
        let mut session =
            open_reference_operands("$flags: list<boolean> = [true, false], $enabled = false", "");
        let original = session.document().unwrap().clone();
        let revision = session.revision().unwrap();
        let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
        let operand = begin_json_callback(&mut session, &builder, "map");
        let operand = builder_answer(&mut session, &operand, "$flags", None);
        let body = builder_answer(&mut session, &operand, "lambda $x1", None);
        let body = builder_answer(&mut session, &body, op, None);
        assert_eq!(body.get("question").unwrap().get("expected"), Some(&text("boolean")));
        let body = builder_answer(&mut session, &body, "$x1", None);
        let body = builder_answer(&mut session, &body, "$enabled", None);
        let complete = finish_json_callback(&mut session, &body);
        assert!(session.document().unwrap().same(&original));
        assert_eq!(session.revision().unwrap(), revision);
        let preview = finish_call_preview(&mut session, &complete);
        assert!(
            source(preview.get("snapshot").unwrap(), "pages/home.dsn")
                .contains(&format!("format-json(map($flags, $x1 -> $x1 {op} $enabled))"))
        );
    }
}

#[test]
fn authoring_known_flex_arguments_offer_native_unary_negation() {
    let mut session = Session::new();
    let page = PAGE.replace(
        "  structure.screen: true",
        "  state.local: { $unit: desen::Flex = 1fr }\n  structure.screen: true",
    ) + "\n  thing widget\n    structure.instance: card\n    weight: 2fr\n";
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(&page)),
                (
                    "templates/card.dsn",
                    text(
                        "thing card\n  structure.template: true\n  structure.parameters: { $weight: desen::Flex = 1fr }\n",
                    ),
                ),
            ]),
        )],
    ));
    reference_fixture_clean(&mut session);
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/widget@weight");
    let builder = builder_answer(&mut session, &builder, "negate", None);
    let builder = builder_answer(&mut session, &builder, "$unit", None);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &builder);
    assert!(source(preview.get("snapshot").unwrap(), "pages/home.dsn").contains("weight: -$unit"));
}

fn binary_callback_preview(states: &str, label: &str, left: &str, right: &str, ty: &str, expression: &str) {
    let mut session = open_reference_operands(states, "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "map");
    let operand = builder_answer(&mut session, &operand, "$values", None);
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    let body = builder_answer(&mut session, &body, label, None);
    let body = builder_answer(&mut session, &body, left, None);
    let body = builder_answer(&mut session, &body, right, None);
    let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("type"), Some(&text(&format!("list<{ty}>"))));
    let complete = finish_json_callback(&mut session, &body);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains(&format!("format-json(map($values, $x1 -> {expression}))"))
    );
}

#[test]
fn authoring_binary_numeric_and_flex_operands_use_native_asymmetric_types() {
    for (label, left, right, ty, expression) in [
        ("* (duration, number)", "$x1", "$factor", "duration", "$x1 * $factor"),
        ("* (number, duration)", "$factor", "$x1", "duration", "$factor * $x1"),
        ("/ (duration, number)", "$x1", "$factor", "duration", "$x1 / $factor"),
        ("/ (duration)", "$x1", "$other", "number", "$x1 / $other"),
    ] {
        binary_callback_preview(
            "$values: list<duration> = [10ms], $factor = 2, $other = 5ms",
            label,
            left,
            right,
            ty,
            expression,
        );
    }
    for (label, left, right, expression) in [
        ("* (desen::Flex, number)", "$x1", "$factor", "$x1 * $factor"),
        ("* (number, desen::Flex)", "$factor", "$x1", "$factor * $x1"),
        ("+ (desen::Flex)", "$x1", "$other", "$x1 + $other"),
        ("- (desen::Flex)", "$x1", "$other", "$x1 - $other"),
    ] {
        binary_callback_preview(
            "$values: list<desen::Flex> = [1fr], $factor = 2, $other: desen::Flex = 2fr",
            label,
            left,
            right,
            "desen::Flex",
            expression,
        );
    }
    binary_callback_preview(
        "$values: list<length> = [10], $factor = 2",
        "/ (number, length)",
        "$factor",
        "$x1",
        "number",
        "$factor / $x1",
    );
}

#[test]
fn authoring_binary_time_operands_preserve_the_native_result_type() {
    for (label, left, right, ty, expression) in [
        ("+ (time, duration)", "$x1", "$delay", "time", "$x1 + $delay"),
        ("+ (duration, time)", "$delay", "$x1", "time", "$delay + $x1"),
        ("- (time, duration)", "$x1", "$delay", "time", "$x1 - $delay"),
        ("- (time)", "$x1", "$other", "duration", "$x1 - $other"),
    ] {
        binary_callback_preview(
            "$values: list<time> = [time(\"2026-01-01T00:00:00Z\")], $delay = 10ms, $other: time = time(\"2025-12-31T00:00:00Z\")",
            label,
            left,
            right,
            ty,
            expression,
        );
    }
}

#[test]
fn authoring_binary_list_addition_infers_from_real_elements() {
    binary_callback_preview(
        "$values: list<list<number>> = [[1], [2]], $tail: list<number> = [3]",
        "+ (list<any>)",
        "$x1",
        "$tail",
        "list<number>",
        "$x1 + $tail",
    );
}

#[test]
fn authoring_binary_ordering_uses_typed_operands_in_any_callbacks() {
    for op in ["<", "<=", ">", ">="] {
        binary_callback_preview(
            "$values: list<text> = [\"a\", \"z\"], $limit = \"m\"",
            &format!("{op} (text)"),
            "$x1",
            "$limit",
            "boolean",
            &format!("$x1 {op} $limit"),
        );
    }
}

#[test]
fn authoring_binary_membership_supports_nullable_elements_and_map_keys() {
    for op in ["in", "not in"] {
        binary_callback_preview(
            "$values: list<number?> = [1], $allowed: list<number?> = [1, none]",
            &format!("{op} (number?, list<number?>)"),
            "$x1",
            "$allowed",
            "boolean",
            &format!("$x1 {op} $allowed"),
        );
        binary_callback_preview(
            "$values: list<text?> = [\"a\"], $lookup: map<number> = { a: 1 }",
            &format!("{op} (text?, map<number>)"),
            "$x1",
            "$lookup",
            "boolean",
            &format!("$x1 {op} $lookup"),
        );
    }
}

#[test]
fn authoring_binary_coalesce_uses_the_present_or_cast_result_type() {
    for ty in ["number?", "any"] {
        binary_callback_preview(
            &format!("$values: list<{ty}> = [1], $fallback = 2"),
            &format!("?? ({ty}, number)"),
            "$x1",
            "$fallback",
            "number",
            "$x1 ?? $fallback",
        );
    }
}

fn template_literal(session: &mut Session, builder: &Json, literal: &str) -> Json {
    let pending = builder_answer(session, builder, "add text", None);
    builder_answer(session, &pending, "<text>", Some(literal))
}

#[test]
fn authoring_text_templates_build_scoped_optional_interpolation() {
    let mut session =
        open_reference_operands("$count = 2, $name: text? = \"Ada\", $flag = true, $delay = 1ms", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "text template", None);
    let builder = template_literal(&mut session, &builder, "Count: ");
    let expression = builder_answer(&mut session, &builder, "add expression", None);
    let labels = builder_choice_labels(&expression);
    assert!(!labels.iter().any(|label| label == "$flag" || label == "$delay" || label == "<text>"));
    let builder = builder_answer(&mut session, &expression, "$count", None);
    let builder = template_literal(&mut session, &builder, "; name: ");
    let expression = builder_answer(&mut session, &builder, "add expression", None);
    let builder = builder_answer(&mut session, &expression, "$name", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &builder);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains(r#"content.text.value: "Count: {$count}; name: {$name}""#)
    );
}

#[test]
fn authoring_text_template_literals_keep_escaping_and_expression_paths() {
    let mut session = open_reference_operands("$count = 2", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "text template", None);
    let builder = template_literal(&mut session, &builder, "");
    let builder = template_literal(&mut session, &builder, "{items} ");
    let builder = template_literal(&mut session, &builder, r#""quoted"\end "#);
    let expression = builder_answer(&mut session, &builder, "add expression", None);
    let builder = builder_answer(&mut session, &expression, "$count", None);
    let builder = template_literal(&mut session, &builder, "");
    let expression = builder_answer(&mut session, &builder, "add expression", None);
    let builder = builder_answer(&mut session, &expression, "$count", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &builder);
    let snapshot = preview.get("snapshot").unwrap();
    let page = source(snapshot, "pages/home.dsn");
    assert!(page.contains(r#"content.text.value: "\{items\} \"quoted\"\\end {$count}{$count}""#), "{page}");
    let mut reopened = Session::new();
    let opened =
        result(&call(&mut reopened, "open", vec![("files", snapshot.get("files").unwrap().clone())])).clone();
    reference_fixture_clean(&mut reopened);
    assert_eq!(source(&opened, "pages/home.dsn"), page);
}

#[test]
fn authoring_text_templates_share_generic_callback_frames_and_typed_expressions() {
    let mut session = open_reference_operands("$values: list<number> = [1, 2], $offset = 3", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "map");
    let operand = builder_answer(&mut session, &operand, "$values", None);
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    let body = builder_answer(&mut session, &body, "text template", None);
    let body = template_literal(&mut session, &body, "Item ");
    let expression = builder_answer(&mut session, &body, "add expression", None);
    let expression = builder_answer(&mut session, &expression, "+ (number)", None);
    assert_eq!(expression.get("question").unwrap().get("expected"), Some(&text("number")));
    let expression = builder_answer(&mut session, &expression, "$x1", None);
    let body = builder_answer(&mut session, &expression, "$offset", None);
    let body = builder_answer(&mut session, &body, "finish", None);
    let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("type"), Some(&text("list<text>")));
    let complete = finish_json_callback(&mut session, &body);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains(r#"format-json(map($values, $x1 -> "Item {$x1 + $offset}"))"#)
    );
}

#[test]
fn authoring_text_template_call_arguments_keep_the_whole_interpolation_grammar() {
    let mut session = open_reference_operands("$word = \"READY\"", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "text template", None);
    let builder = template_literal(&mut session, &builder, "Lower ");
    let expression = builder_answer(&mut session, &builder, "add expression", None);
    let nav = builder_references(&mut session, &expression, Json::Array(Vec::new()));
    let argument = begin_call_operation(&mut session, &expression, &nav, "lower");
    let labels = builder_choice_labels(&argument);
    assert!(!labels.iter().any(|label| label == "<text>"), "{labels:?}");
    assert!(labels.iter().any(|label| label == "$word"));
    let complete = builder_answer(&mut session, &argument, "$word", None);
    let builder = result(&use_reference(&mut session, &complete, Json::Array(Vec::new()))).clone();
    let builder = builder_answer(&mut session, &builder, "finish", None);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &builder);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains(r#"content.text.value: "Lower {lower($word)}""#)
    );
}

fn match_arm(session: &mut Session, builder: &Json, pattern: &str, body: &str) -> Json {
    let pattern_question = builder_answer(session, builder, "add arm", None);
    let body_question = builder_answer(session, &pattern_question, pattern, None);
    builder_answer(session, &body_question, "<text>", Some(body))
}

#[test]
fn authoring_match_subject_builds_finite_arms_without_authored_fallback() {
    let mut session = open_reference_operands("$size: sm | md | lg = sm", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "match subject", None);
    let builder = builder_answer(&mut session, &builder, "$size", None);
    assert!(!builder_choice_labels(&builder).iter().any(|s| s == "finish"));
    let builder = match_arm(&mut session, &builder, "sm", "Small");
    let patterns = builder_answer(&mut session, &builder, "add arm", None);
    assert!(!builder_choice_labels(&patterns).iter().any(|s| s == "sm"));
    let body = builder_answer(&mut session, &patterns, "md", None);
    let builder = builder_answer(&mut session, &body, "<text>", Some("Medium"));
    let builder = match_arm(&mut session, &builder, "lg", "Large");
    let builder = builder_answer(&mut session, &builder, "finish", None);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &builder);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains(r#"match $size { sm: "Small", md: "Medium", lg: "Large" }"#)
    );
}

#[test]
fn authoring_match_type_patterns_narrow_optional_record_bodies() {
    let mut session =
        open_reference_operands("$user: User? = { name: \"Ada\" }", "type User\n  name: text\n");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "match subject", None);
    let builder = builder_answer(&mut session, &builder, "$user", None);
    let builder = match_arm(&mut session, &builder, "none", "Guest");
    let patterns = builder_answer(&mut session, &builder, "add arm", None);
    assert!(!builder_choice_labels(&patterns).iter().any(|s| s == "number"));
    let body = builder_answer(&mut session, &patterns, "User", None);
    let nav = walk_reference(&mut session, &body, &["$user", "$user.name"]);
    let path = nav.get("path").unwrap().clone();
    let builder = result(&use_reference(&mut session, &body, path)).clone();
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains(r#"match $user { none: "Guest", User: $user.name }"#)
    );
}

#[test]
fn authoring_guard_match_uses_presence_scope_and_requires_a_real_default() {
    let mut session = open_reference_operands("$name: text? = \"Ada\"", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "match guards", None);
    let test = builder_answer(&mut session, &builder, "add arm", None);
    let body = builder_answer(&mut session, &test, "$name", None);
    let builder = builder_answer(&mut session, &body, "$name", None);
    assert!(!builder_choice_labels(&builder).iter().any(|s| s == "finish"));
    let body = builder_answer(&mut session, &builder, "default arm", None);
    let builder = builder_answer(&mut session, &body, "<text>", Some("Guest"));
    let labels = builder_choice_labels(&builder);
    assert!(!labels.iter().any(|s| s == "add arm" || s == "default arm"));
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains(r#"match { $name: $name, _: "Guest" }"#)
    );
}

#[test]
fn authoring_match_tuple_builds_component_patterns_without_a_cartesian_menu() {
    let mut session = open_reference_operands("$a = false, $b = true", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "match tuple", None);
    let builder = builder_answer(&mut session, &builder, "$a", None);
    let builder = builder_answer(&mut session, &builder, "$b", None);
    let mut builder = builder_answer(&mut session, &builder, "build arms", None);
    for (a, b, value) in [
        ("true", "true", "Both"),
        ("true", "false", "A"),
        ("false", "true", "B"),
        ("false", "false", "Neither"),
    ] {
        let pattern = builder_answer(&mut session, &builder, "add arm", None);
        let pattern = builder_answer(&mut session, &pattern, "tuple", None);
        let pattern = builder_answer(&mut session, &pattern, a, None);
        let body = builder_answer(&mut session, &pattern, b, None);
        builder = builder_answer(&mut session, &body, "<text>", Some(value));
    }
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    assert!(source(preview.get("snapshot").unwrap(), "pages/home.dsn")
        .contains(r#"match ($a, $b) { (true, true): "Both", (true, false): "A", (false, true): "B", (false, false): "Neither" }"#));
}

#[test]
fn authoring_match_pattern_alternatives_share_native_coverage() {
    let mut session = open_reference_operands("$size: sm | md | lg = sm", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "match subject", None);
    let builder = builder_answer(&mut session, &builder, "$size", None);
    let pattern = builder_answer(&mut session, &builder, "add arm", None);
    let pattern = builder_answer(&mut session, &pattern, "alternatives", None);
    let pattern = builder_answer(&mut session, &pattern, "sm", None);
    let pattern = builder_answer(&mut session, &pattern, "md", None);
    let body = builder_answer(&mut session, &pattern, "use pattern", None);
    let builder = builder_answer(&mut session, &body, "<text>", Some("Compact"));
    let builder = match_arm(&mut session, &builder, "lg", "Large");
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains(r#"match $size { sm | md: "Compact", lg: "Large" }"#)
    );
}

#[test]
fn authoring_match_generic_callback_joins_real_record_arms_and_prior_fields() {
    let mut session = open_reference_operands("$values: list<boolean> = [true, false]", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let operand = begin_json_callback(&mut session, &builder, "map");
    let operand = builder_answer(&mut session, &operand, "$values", None);
    let body = builder_answer(&mut session, &operand, "lambda $x1", None);
    let body = builder_answer(&mut session, &body, "match subject", None);
    let body = builder_answer(&mut session, &body, "$x1", None);
    let pattern = builder_answer(&mut session, &body, "add arm", None);
    let arm = builder_answer(&mut session, &pattern, "true", None);
    let arm = builder_answer(&mut session, &arm, "record", None);
    let arm = builder_answer(&mut session, &arm, "<name>", Some("label"));
    let arm = builder_answer(&mut session, &arm, "<text>", Some("Enabled"));
    let body = builder_answer(&mut session, &arm, "finish", None);
    let pattern = builder_answer(&mut session, &body, "add arm", None);
    let arm = builder_answer(&mut session, &pattern, "false", None);
    let arm = builder_answer(&mut session, &arm, "record", None);
    assert!(builder_choice_labels(&arm).iter().any(|s| s == "label"));
    let arm = builder_answer(&mut session, &arm, "label", None);
    let arm = builder_answer(&mut session, &arm, "<text>", Some("Disabled"));
    let body = builder_answer(&mut session, &arm, "finish", None);
    let body = builder_answer(&mut session, &body, "finish", None);
    let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("type"), Some(&text("list<{ label: text }>")));
    let complete = finish_json_callback(&mut session, &body);
    let preview = finish_call_preview(&mut session, &complete);
    assert!(source(preview.get("snapshot").unwrap(), "pages/home.dsn").contains(
        r#"map($values, $x1 -> match $x1 { true: { label: "Enabled" }, false: { label: "Disabled" } })"#
    ));
}

#[test]
fn authoring_match_whole_type_pattern_finishes_without_default() {
    let mut session = open_reference_operands("$word: text = \"one\"", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "match subject", None);
    let builder = builder_answer(&mut session, &builder, "$word", None);
    let builder = match_arm(&mut session, &builder, "text", "All");
    assert!(builder_choice_labels(&builder).iter().any(|label| label == "finish"));
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn").contains(r#"match $word { text: "All" }"#)
    );
}

#[test]
fn authoring_tuple_pattern_choices_reject_already_covered_rectangle() {
    let mut session = open_reference_operands("$a = true, $b = false", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let builder = builder_answer(&mut session, &builder, "match tuple", None);
    let builder = builder_answer(&mut session, &builder, "$a", None);
    let builder = builder_answer(&mut session, &builder, "$b", None);
    let builder = builder_answer(&mut session, &builder, "build arms", None);
    let pattern = builder_answer(&mut session, &builder, "add arm", None);
    let pattern = builder_answer(&mut session, &pattern, "tuple", None);
    let pattern = builder_answer(&mut session, &pattern, "true", None);
    let body = builder_answer(&mut session, &pattern, "_", None);
    let builder = builder_answer(&mut session, &body, "<text>", Some("First"));
    let pattern = builder_answer(&mut session, &builder, "add arm", None);
    let pattern = builder_answer(&mut session, &pattern, "tuple", None);
    let labels = builder_choice_labels(&pattern);
    assert!(!labels.iter().any(|label| label == "true"), "{labels:?}");
    let pattern = builder_answer(&mut session, &pattern, "false", None);
    let body = builder_answer(&mut session, &pattern, "_", None);
    let builder = builder_answer(&mut session, &body, "<text>", Some("Second"));
    let builder = builder_answer(&mut session, &builder, "finish", None);
    finish_call_preview(&mut session, &builder);
}

fn type_builder_start(session: &mut Session, target: &str, part: Option<&str>) -> Json {
    let revision = session.revision().unwrap();
    let mut fields = vec![("expected_revision", text(&revision)), ("target", text(target))];
    if let Some(part) = part {
        fields.push(("part", text(part)));
    }
    result(&call(session, "builder-start", fields)).clone()
}

#[test]
fn authoring_type_builder_constructs_nested_native_type_nodes() {
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![(
            "types.dsn",
            text("type User\n  name: text\n\n// Keep the alias note.\ntype Payload = text\n"),
        )],
    ));
    reference_fixture_clean(&mut session);
    let original = session.document().unwrap().clone();
    let builder = type_builder_start(&mut session, "types.dsn#type:Payload/alias", None);
    assert_eq!(builder.get("question").unwrap().get("expected"), Some(&Json::Null));
    let builder = builder_answer(&mut session, &builder, "record type", None);
    let builder = builder_answer(&mut session, &builder, "add field", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("users"));
    let builder = builder_answer(&mut session, &builder, "list type", None);
    let builder = builder_answer(&mut session, &builder, "optional type", None);
    let builder = builder_answer(&mut session, &builder, "User", None);
    let builder = builder_answer(&mut session, &builder, "add field", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("labels"));
    let builder = builder_answer(&mut session, &builder, "map type", None);
    let builder = builder_answer(&mut session, &builder, "text", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    assert_eq!(builder.get("question"), Some(&Json::Null));
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &builder);
    let snapshot = preview.get("snapshot").unwrap();
    let file = source(snapshot, "types.dsn");
    assert!(file.contains("type Payload = { users: list<User?>, labels: map<text> }"), "{file}");
    assert!(file.contains("// Keep the alias note."));
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    let mut reopened = Session::new();
    result(&call(&mut reopened, "open", vec![("files", applied.get("files").unwrap().clone())]));
    reference_fixture_clean(&mut reopened);
}

#[test]
fn authoring_type_builder_uses_native_union_and_recursive_type_rules() {
    let mut session = Session::new();
    result(&open(&mut session, vec![("types.dsn", text("type Payload\n  value: text\n"))]));
    reference_fixture_clean(&mut session);
    let builder = type_builder_start(&mut session, "types.dsn#type:Payload/field:value", None);
    assert!(!builder_choice_labels(&builder).contains(&"Payload".to_string()), "unguarded recursive type");
    let builder = builder_answer(&mut session, &builder, "union type", None);
    let builder = builder_answer(&mut session, &builder, "number", None);
    let choices = builder_choice_labels(&builder);
    assert!(!choices.contains(&"length".to_string()) && !choices.contains(&"angle".to_string()));
    assert!(!choices.contains(&"number".to_string()));
    let builder = builder_answer(&mut session, &builder, "text", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "types.dsn");
    assert!(file.contains("value: number | text"), "{file}");
}

#[test]
fn authoring_type_builder_preserves_contract_result_placement_rules() {
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![("contract.dsn", text("data rows(query: text): list<text>\n\naction send(body: text): text\n"))],
    ));
    reference_fixture_clean(&mut session);
    let parameter = type_builder_start(&mut session, "contract.dsn#action:send/param:body", None);
    let choices = builder_choice_labels(&parameter);
    assert!(choices.contains(&"file".to_string()));
    for forbidden in ["stream type", "source type", "handle type", "bind type", "image", "action"] {
        assert!(!choices.contains(&forbidden.to_string()), "{forbidden}");
    }
    let data = type_builder_start(&mut session, "contract.dsn#data:rows/result", None);
    assert!(!builder_choice_labels(&data).contains(&"stream type".to_string()));
    let builder = type_builder_start(&mut session, "contract.dsn#action:send/result", None);
    let builder = builder_answer(&mut session, &builder, "stream type", None);
    assert!(!builder_choice_labels(&builder).contains(&"stream type".to_string()));
    let builder = builder_answer(&mut session, &builder, "text", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "contract.dsn");
    assert!(file.contains("action send(body: text): stream<text>"), "{file}");
    assert!(file.contains("data rows(query: text): list<text>"));
}

#[test]
fn authoring_type_builder_edits_parameter_types_without_inventing_defaults() {
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![
            (
                "templates/field.dsn",
                text(
                    "thing field\n  structure.template: true\n  structure.parameters: { $selected: text?, $steps: number range \"1..8\" = 3 }\n",
                ),
            ),
            ("variables/space.dsn", text("variables space: length\n  small: 4\n")),
        ],
    ));
    reference_fixture_clean(&mut session);
    let original = session.document().unwrap().clone();
    let target = "templates/field.dsn#field@structure.parameters:$selected";
    let builder = type_builder_start(&mut session, target, Some("type"));
    assert!(builder_choice_labels(&builder).contains(&"var(space)".to_string()));
    let builder = builder_answer(&mut session, &builder, "bind type", None);
    assert_eq!(builder.get("draft").unwrap().get("$type"), Some(&text("bind ?")));
    assert!(!builder_choice_labels(&builder).contains(&"bind type".to_string()));
    let builder = builder_answer(&mut session, &builder, "text", None);
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "templates/field.dsn");
    assert!(file.contains("$selected: bind text"), "{file}");
    assert!(!file.contains("$selected: bind text ="), "absent default must stay absent");
    assert!(file.contains("$steps: number range \"1..8\" = 3"));
}

#[test]
fn authoring_type_builder_keeps_optional_local_entry_metadata_and_scope() {
    let mut session = open_reference_operands("$items: list<text>?, $count = 3", "");
    let original = session.document().unwrap().clone();
    let builder = type_builder_start(&mut session, "pages/home.dsn#home@state.local:$items", Some("type"));
    let choices = builder_choice_labels(&builder);
    for forbidden in ["source type", "bind type", "thing", "action", "number"] {
        assert!(!choices.contains(&forbidden.to_string()), "{forbidden}");
    }
    let builder = builder_answer(&mut session, &builder, "optional type", None);
    let builder = builder_answer(&mut session, &builder, "list type", None);
    let builder = builder_answer(&mut session, &builder, "number", None);
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &builder);
    let page = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(page.contains("$items: list<number>?"), "{page}");
    assert!(!page.contains("$items: list<number>? ="));
    assert!(page.contains("$count = 3"));
}

#[test]
fn authoring_type_builder_generates_names_and_extends_symbol_unions() {
    let mut session = Session::new();
    result(&open(&mut session, vec![("types.dsn", text("type Choices = symbol-1\n"))]));
    reference_fixture_clean(&mut session);
    let builder = type_builder_start(&mut session, "types.dsn#type:Choices/alias", None);
    let builder = builder_answer(&mut session, &builder, "symbol member", None);
    assert!(!builder_choice_labels(&builder).contains(&"symbol-1".to_string()), "no-op is not an answer");
    let builder = builder_answer(&mut session, &builder, "<name>", Some("symbol-2"));
    let preview = finish_call_preview(&mut session, &builder);
    assert!(source(preview.get("snapshot").unwrap(), "types.dsn").contains("type Choices = symbol-2"));

    let builder = type_builder_start(&mut session, "types.dsn#type:Choices/alias", None);
    let builder = builder_answer(&mut session, &builder, "union type", None);
    let builder = builder_answer(&mut session, &builder, "symbol member", None);
    let builder = builder_answer(&mut session, &builder, "symbol-1", None);
    let builder = builder_answer(&mut session, &builder, "symbol member", None);
    let builder = builder_answer(&mut session, &builder, "symbol-2", None);
    let builder = builder_answer(&mut session, &builder, "add type", None);
    let builder = builder_answer(&mut session, &builder, "symbol member", None);
    let builder = builder_answer(&mut session, &builder, "symbol-3", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "types.dsn");
    assert!(file.contains("type Choices = symbol-1 | symbol-2 | symbol-3"), "{file}");

    let builder = type_builder_start(&mut session, "types.dsn#type:Choices/alias", None);
    let builder = builder_answer(&mut session, &builder, "union type", None);
    let builder = builder_answer(&mut session, &builder, "symbol member", None);
    let builder = builder_answer(&mut session, &builder, "symbol-1", None);
    let builder = builder_answer(&mut session, &builder, "list type", None);
    let builder = builder_answer(&mut session, &builder, "symbol member", None);
    let builder = builder_answer(&mut session, &builder, "symbol-1", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "types.dsn");
    assert!(
        file.contains("type Choices = symbol-1 | list<symbol-1>"),
        "container starts its own group: {file}"
    );

    let builder = type_builder_start(&mut session, "types.dsn#type:Choices/alias", None);
    let builder = builder_answer(&mut session, &builder, "union type", None);
    let builder = builder_answer(&mut session, &builder, "symbol member", None);
    let builder = builder_answer(&mut session, &builder, "symbol-1", None);
    let builder = builder_answer(&mut session, &builder, "union type", None);
    let builder = builder_answer(&mut session, &builder, "symbol member", None);
    let builder = builder_answer(&mut session, &builder, "symbol-2", None);
    let builder = builder_answer(&mut session, &builder, "symbol member", None);
    let builder = builder_answer(&mut session, &builder, "symbol-3", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "types.dsn");
    assert!(
        file.contains("type Choices = symbol-1 | symbol-2 | symbol-3"),
        "nested union shares its group: {file}"
    );
}

#[test]
fn authoring_type_builder_keeps_work_scope_and_stale_token_boundaries() {
    let mut session = Session::new();
    let scope = work_scope("selection", Some(&["types.dsn#type:Owned"]), Some(&[]));
    result(&open_scoped(
        &mut session,
        scope,
        vec![
            ("package.dsn", text(MANIFEST)),
            ("pages/home.dsn", text(PAGE)),
            ("types.dsn", text("type Owned = text\n\ntype Foreign = text\n")),
        ],
    ));
    reference_fixture_clean(&mut session);
    let revision = session.revision().unwrap();
    let builder = type_builder_start(&mut session, "types.dsn#type:Owned/alias", None);
    let builder = builder_answer(&mut session, &builder, "number", None);
    let refused = call(
        &mut session,
        "builder-start",
        vec![("expected_revision", text(&revision)), ("target", text("types.dsn#type:Foreign/alias"))],
    );
    assert_eq!(code(&refused), "command-refused");
    let preview = finish_call_preview(&mut session, &builder);
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    let file = source(&applied, "types.dsn");
    assert!(file.contains("type Owned = number"), "{file}");
    assert!(file.contains("type Foreign = text"), "{file}");
    let stale = call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", builder.get("builder").unwrap().clone())],
    );
    assert_eq!(code(&stale), "stale-revision");
    reference_fixture_clean(&mut session);
}

#[test]
fn authoring_type_builder_reseeds_only_unanswered_type_siblings() {
    let mut session = Session::new();
    result(&open(&mut session, vec![("types.dsn", text("type Payload = boolean\n"))]));
    reference_fixture_clean(&mut session);
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = type_builder_start(&mut session, "types.dsn#type:Payload/alias", None);
    let builder = builder_answer(&mut session, &builder, "union type", None);
    let builder = builder_answer(&mut session, &builder, "text", None);
    let choices = builder_choice_labels(&builder);
    assert!(choices.contains(&"number".to_string()));
    assert!(!choices.contains(&"text".to_string()));
    assert!(session.document().unwrap().same(&original));
    assert_eq!(
        code(&call(
            &mut session,
            "builder-finish",
            vec![
                ("expected_revision", text(&revision)),
                ("builder", builder.get("builder").unwrap().clone()),
            ]
        )),
        "command-refused",
        "private sibling seed is not an authored answer"
    );
    let builder = builder_answer(&mut session, &builder, "number", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "types.dsn");
    assert!(file.contains("type Payload = text | number"), "answered text must stay: {file}");
}

#[test]
fn authoring_declaration_builder_adds_named_optional_local_without_a_default() {
    let mut session = open_reference_operands("$count = 3", "");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home@state.local");
    assert!(builder_choice_labels(&builder).contains(&"add entry".to_string()));
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("selection"));
    let builder = builder_answer(&mut session, &builder, "optional type", None);
    let builder = builder_answer(&mut session, &builder, "list type", None);
    let builder = builder_answer(&mut session, &builder, "text", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("$selection: list<text>?"), "{file}");
    assert!(!file.contains("$selection: list<text>? ="), "{file}");
    assert!(file.contains("$count = 3"), "{file}");
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    let mut reopened = Session::new();
    result(&call(&mut reopened, "open", vec![("files", applied.get("files").unwrap().clone())]));
    reference_fixture_clean(&mut reopened);
}

#[test]
fn authoring_declaration_builder_constructs_local_type_and_default_in_one_draft() {
    let mut session = open_reference_operands("$count = 3", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home@state.local");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("counts"));
    let builder = builder_answer(&mut session, &builder, "list type", None);
    let builder = builder_answer(&mut session, &builder, "number", None);
    assert!(!builder_choice_labels(&builder).contains(&"finish entry".to_string()));
    let builder = builder_answer(&mut session, &builder, "add default", None);
    let builder = builder_answer(&mut session, &builder, "list", None);
    let builder = builder_answer(&mut session, &builder, "$count", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("$counts: list<number> = [$count]"), "{file}");
}

#[test]
fn authoring_declaration_builder_adds_parameter_with_constant_default() {
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![(
            "templates/field.dsn",
            text(
                "thing field\n  structure.template: true\n  structure.parameters: { $caption: text = \"Keep\" }\n",
            ),
        )],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "templates/field.dsn#field@structure.parameters");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    assert!(builder_choice_labels(&builder).contains(&"param1".to_string()));
    let builder = builder_answer(&mut session, &builder, "<name>", Some("columns"));
    let builder = builder_answer(&mut session, &builder, "number", None);
    let builder = builder_answer(&mut session, &builder, "add default", None);
    assert!(!builder_choice_labels(&builder).contains(&"$caption".to_string()));
    let builder = builder_answer(&mut session, &builder, "<number>", Some("7"));
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "templates/field.dsn");
    assert!(file.contains("$columns: number = 7"), "{file}");
    assert!(file.contains("$caption: text = \"Keep\""), "{file}");
}

#[test]
fn authoring_declaration_builder_adds_optional_parameter_without_authored_witness() {
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![("templates/field.dsn", text("thing field\n  structure.template: true\n"))],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "templates/field.dsn#field@structure.parameters");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "param1", None);
    let builder = builder_answer(&mut session, &builder, "optional type", None);
    let builder = builder_answer(&mut session, &builder, "text", None);
    assert!(!builder_choice_labels(&builder).contains(&"add default".to_string()));
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "templates/field.dsn");
    assert!(file.contains("$param1: text?"), "{file}");
    assert!(!file.contains("$param1: text? ="), "{file}");
}

#[test]
fn authoring_declaration_builder_adds_reactive_derived_from_current_scope() {
    let mut session = open_reference_operands("$count = 3", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home@state.derived");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("total"));
    let builder = builder_answer(&mut session, &builder, "number", None);
    assert!(!builder_choice_labels(&builder).contains(&"finish entry".to_string()));
    let builder = builder_answer(&mut session, &builder, "add default", None);
    let builder = builder_answer(&mut session, &builder, "$count", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("state.derived: { $total: number = $count }"), "{file}");
}

#[test]
fn authoring_declaration_builder_rejects_duplicate_names_and_keeps_draft_token() {
    let mut session = open_reference_operands("$count = 3", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home@state.local");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let Json::Array(choices) = builder.get("question").unwrap().get("choices").unwrap() else {
        panic!("missing declaration name question");
    };
    let choice = choices.iter().find(|choice| choice.get("label") == Some(&text("<name>"))).unwrap();
    let revision = session.revision().unwrap();
    let refused = call(
        &mut session,
        "builder-answer",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("choice", choice.get("id").unwrap().clone()),
            ("text", text("count")),
        ],
    );
    assert_eq!(code(&refused), "command-refused");
    let builder = builder_answer(&mut session, &builder, "<name>", Some("selected"));
    let builder = builder_answer(&mut session, &builder, "optional type", None);
    let builder = builder_answer(&mut session, &builder, "text", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    assert!(source(&applied, "pages/home.dsn").contains("$count = 3"));
    let stale = call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", builder.get("builder").unwrap().clone())],
    );
    assert_eq!(code(&stale), "stale-revision");
}

#[test]
fn authoring_declaration_builder_preserves_inferred_local_scalar_type() {
    let mut session = open_reference_operands("$count = 3", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home@state.local");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("offset"));
    let builder = builder_answer(&mut session, &builder, "infer type", None);
    let builder = builder_answer(&mut session, &builder, "add default", None);
    let builder = builder_answer(&mut session, &builder, "<number>", Some("42"));
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("$offset = 42"), "{file}");
    assert!(!file.contains("$offset:"), "{file}");
}

#[test]
fn authoring_declaration_builder_preserves_inferred_derived_type() {
    let mut session = open_reference_operands("$count = 3", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home@state.derived");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("total"));
    let builder = builder_answer(&mut session, &builder, "infer type", None);
    let builder = builder_answer(&mut session, &builder, "add default", None);
    let builder = builder_answer(&mut session, &builder, "$count", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("state.derived: { $total = $count }"), "{file}");
}

#[test]
fn authoring_declaration_builder_constructs_parameter_range_and_default() {
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![("templates/field.dsn", text("thing field\n  structure.template: true\n"))],
    ));
    let builder = builder_start(&mut session, "templates/field.dsn#field@structure.parameters");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("columns"));
    let builder = builder_answer(&mut session, &builder, "number", None);
    let builder = builder_answer(&mut session, &builder, "add range", None);
    let builder = builder_answer(&mut session, &builder, "<text>", Some("2..8"));
    let builder = builder_answer(&mut session, &builder, "add default", None);
    let builder = builder_answer(&mut session, &builder, "<number>", Some("7"));
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "templates/field.dsn");
    assert!(file.contains("$columns: number range \"2..8\" = 7"), "{file}");
}

#[test]
fn authoring_declaration_builder_history_selects_only_local_cells() {
    let mut session = open_reference_operands("$count = 3, $query = \"Keep\"", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home@state.history");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let labels = builder_choice_labels(&builder);
    assert!(labels.contains(&"count".to_string()) && labels.contains(&"query".to_string()));
    assert!(!labels.contains(&"<name>".to_string()));
    let builder = builder_answer(&mut session, &builder, "count", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    assert!(!builder_choice_labels(&builder).contains(&"count".to_string()));
    let builder = builder_answer(&mut session, &builder, "query", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("state.history: { $count, $query }"), "{file}");
}

#[test]
fn authoring_declaration_builder_persistence_uses_local_name_and_explicit_key() {
    let mut session = open_reference_operands("$count = 3", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home@state.persistence");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "count", None);
    let builder = builder_answer(&mut session, &builder, "edit key", None);
    let builder = builder_answer(&mut session, &builder, "<text>", Some("preferences.count"));
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("state.persistence: { $count key \"preferences.count\" }"), "{file}");
}

#[test]
fn authoring_declaration_builder_constructs_untyped_and_record_payload_events() {
    let mut session = open_reference_operands("$count = 3", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home@events.custom");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("refresh"));
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("choose"));
    let builder = builder_answer(&mut session, &builder, "add payload", None);
    assert!(!builder_choice_labels(&builder).contains(&"number".to_string()));
    let builder = builder_answer(&mut session, &builder, "record type", None);
    let builder = builder_answer(&mut session, &builder, "add field", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("id"));
    let builder = builder_answer(&mut session, &builder, "text", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("events.custom: [refresh, choose: { id: text }]"), "{file}");
}

#[test]
fn authoring_declaration_builder_constructs_named_data_call_and_optional_argument() {
    let mut session = Session::new();
    let page = PAGE.replace(
        "  structure.screen: true",
        "  state.local: { $query = \"Keep\" }\n  structure.screen: true",
    );
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(&page)),
                (
                    "contract.dsn",
                    text("data rows(query: text, limit: number?): list<text>\n\naction archive(): none\n"),
                ),
            ]),
        )],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home@data.binding");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "<name>", Some("rows"));
    assert!(!builder_choice_labels(&builder).contains(&"archive".to_string()));
    let builder = builder_answer(&mut session, &builder, "rows", None);
    let builder = builder_answer(&mut session, &builder, "$query", None);
    let builder = builder_answer(&mut session, &builder, "add argument limit", None);
    let builder = builder_answer(&mut session, &builder, "<number>", Some("20"));
    let builder = builder_answer(&mut session, &builder, "finish call", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("data.binding: { $rows = rows(query: $query, limit: 20) }"), "{file}");
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    let mut reopened = Session::new();
    result(&call(&mut reopened, "open", vec![("files", applied.get("files").unwrap().clone())]));
    reference_fixture_clean(&mut reopened);
}

fn open_bind_operand_fixture(states: &str, left: &str) -> Session {
    let mut session = Session::new();
    let mut page = PAGE.replace(
        "  structure.screen: true",
        &format!(
            "  state.local: {{ {states}, $free = \"Free\", $spare = \"Spare\" }}\n  structure.screen: true",
        ),
    );
    page.push_str(&format!(
        "\n  thing field\n    structure.instance: pair\n    left: {left}\n    right: $free\n"
    ));
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(&page)),
                (
                    "templates/pair.dsn",
                    text(
                        "thing pair\n  structure.template: true\n  structure.parameters: { $left: bind any, $right: bind any }\n",
                    ),
                ),
            ]),
        )],
    ));
    reference_fixture_clean(&mut session);
    session
}

#[test]
fn authoring_bind_operand_rejects_aliasing_index_before_returning_to_browser() {
    let mut session = open_bind_operand_fixture("$items: list<text> = [\"A\", \"B\"]", "$items[0]");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/field@right");
    let navigation = walk_reference(&mut session, &builder, &["$items"]);
    let operand = reference_operation(&mut session, &builder, &navigation, "index", None, false);
    let labels = builder_choice_labels(&operand);
    assert!(!labels.contains(&"0".to_string()), "an aliasing bind index was offered: {labels:?}");
    let Json::Array(choices) = operand.get("question").unwrap().get("choices").unwrap() else {
        panic!("no index question")
    };
    let input = choices.iter().find(|choice| choice.get("label") == Some(&text("<number>"))).unwrap();
    let revision = session.revision().unwrap();
    let refused = call(
        &mut session,
        "builder-answer",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", operand.get("builder").unwrap().clone()),
            ("choice", input.get("id").unwrap().clone()),
            ("text", text("0")),
        ],
    );
    assert_eq!(code(&refused), "command-refused");
    let ready = builder_answer(&mut session, &operand, "<number>", Some("1"));
    let complete = result(&use_reference(&mut session, &ready, Json::Array(Vec::new()))).clone();
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &complete);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("right: $items[1]"), "{file}");
    assert!(file.contains("left: $items[0]"), "{file}");
}

#[test]
fn authoring_bind_operand_checks_member_and_literal_index_aliases_together() {
    let mut session =
        open_bind_operand_fixture("$values: map<text> = { key: \"A\", other: \"B\" }", "$values.key");
    let builder = builder_start(&mut session, "pages/home.dsn#home/field@right");
    let navigation = walk_reference(&mut session, &builder, &["$values"]);
    let operand = reference_operation(&mut session, &builder, &navigation, "index", None, false);
    let Json::Array(choices) = operand.get("question").unwrap().get("choices").unwrap() else {
        panic!("no map key question")
    };
    let input = choices.iter().find(|choice| choice.get("label") == Some(&text("<text>"))).unwrap();
    let revision = session.revision().unwrap();
    let response = call(
        &mut session,
        "builder-answer",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", operand.get("builder").unwrap().clone()),
            ("choice", input.get("id").unwrap().clone()),
            ("text", text("key")),
        ],
    );
    assert_eq!(
        response.get("ok"),
        Some(&Json::Bool(false)),
        "alias operand escaped its question: {}",
        response.to_text()
    );
    assert_eq!(code(&response), "command-refused");
    let ready = builder_answer(&mut session, &operand, "<text>", Some("other"));
    let complete = result(&use_reference(&mut session, &ready, Json::Array(Vec::new()))).clone();
    let preview = finish_call_preview(&mut session, &complete);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("right: $values[\"other\"]"), "{file}");
}

fn authoring_runtime_engine(snapshot: &Json) -> crate::engine::Engine {
    use crate::base::archive::{Archive, Entry};
    use desen_frame::{Launch, Load, Message, MessageBody};
    let Json::Object(files) = snapshot.get("files").unwrap() else { panic!("no files") };
    let entries = files
        .iter()
        .map(|(path, source)| {
            let Json::String(source) = source else { panic!("this fixture has text files only") };
            Entry { path: path.to_string(), bytes: source.as_bytes().to_vec() }
        })
        .collect();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = crate::engine::Engine::new();
    let crate::engine::Reply::Load(loaded) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("no load result")
    };
    assert!(loaded.ok, "{:#?}", loaded.diagnostics);
    let mut environment = crate::engine::default_environment();
    environment.viewport.width = 320.0;
    environment.viewport.height = 240.0;
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let crate::engine::Reply::Tick(out) = engine.send(Message { t: 3.0, body: MessageBody::Tick }) else {
        panic!("no tick")
    };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    engine
}

#[test]
fn authoring_runtime_readouts_discover_peer_declarations_and_react_in_engine() {
    use desen_frame::{Input, InputKind, KeyInput, KeyPhase, Message, MessageBody, Modifiers};
    let mut session = Session::new();
    let mut page = PAGE.replace("  structure.screen: true", "  state.local: { $count = 3 }\n  state.derived: { $read = @title.content.text.value }\n  interaction.keyboard.key(\"n\"): increment $count\n  structure.screen: true");
    page.push_str("\n  thing peer\n    state.derived: { $label = \"{$count}\" }\n");
    result(&call(
        &mut session,
        "open",
        vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))]))],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let navigation = walk_reference(&mut session, &builder, &["@peer"]);
    let path = reference_path(&navigation, "@peer.$label");
    let complete = result(&use_reference(&mut session, &builder, path)).clone();
    let preview = finish_call_preview(&mut session, &complete);
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    assert!(source(&applied, "pages/home.dsn").contains("content.text.value: @peer.$label"));
    let mut engine = authoring_runtime_engine(&applied);
    assert_eq!(engine.state("screens/home.dsn#home", "read"), Some(Value::text("3")));
    engine.send(Message {
        t: 10.0,
        body: MessageBody::Input(Input {
            id: 1,
            kind: InputKind::Key(KeyInput {
                kind: KeyPhase::Down,
                key: "n".into(),
                physical: "n".into(),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }),
        }),
    });
    let crate::engine::Reply::Tick(out) = engine.send(Message { t: 11.0, body: MessageBody::Tick }) else {
        panic!("no tick")
    };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    assert_eq!(engine.state("screens/home.dsn#home", "read"), Some(Value::text("4")));
}

#[test]
fn authoring_runtime_lookup_navigates_capabilities_without_exposing_state_of_dynamic_receiver() {
    let mut session = open_reference_operands("$target = \"chosen\"", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let navigation = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    let operand = reference_operation(&mut session, &builder, &navigation, "thing-id", None, false);
    let ready = builder_answer(&mut session, &operand, "$target", None);
    let navigation = builder_references(&mut session, &ready, Json::Array(Vec::new()));
    let Some(Json::Array(entries)) = navigation.get("entries") else { panic!("no lookup capabilities") };
    assert!(entries.iter().any(|entry| entry.get("label") == Some(&text("@{$target}.content.text.value"))));
    assert!(
        !entries.iter().any(
            |entry| matches!(entry.get("label"), Some(Json::String(label)) if label.contains(".$target"))
        )
    );
    let path = reference_path(&navigation, "@{$target}.content.text.value");
    let selected = builder_references(&mut session, &ready, path.clone());
    assert_eq!(selected.get("current").unwrap().get("writable"), Some(&Json::Null));
    // A lookup can miss. Build its ordinary optional fallback in the enclosing
    // text question rather than inventing a present receiver type.
    assert_eq!(selected.get("current").unwrap().get("type"), Some(&text("text?")));
    let revision = session.revision().unwrap();
    let cancelled = result(&call(
        &mut session,
        "builder-reference-cancel",
        vec![("expected_revision", text(&revision)), ("builder", ready.get("builder").unwrap().clone())],
    ))
    .clone();
    assert!(cancelled.get("question").is_some());
}

#[test]
fn authoring_declaration_builder_rebuilds_existing_entry_without_reordering_siblings() {
    let mut session = open_reference_operands("$first = 1, $count = 3, $last = 5", "");
    let original = session.document().unwrap().clone();
    let target = "pages/home.dsn#home@state.local:$count";
    let builder = builder_start(&mut session, target);
    assert_eq!(builder.get("target"), Some(&text(target)));
    let builder = builder_answer(&mut session, &builder, "list type", None);
    let builder = builder_answer(&mut session, &builder, "number", None);
    let builder = builder_answer(&mut session, &builder, "add default", None);
    let builder = builder_answer(&mut session, &builder, "list", None);
    let builder = builder_answer(&mut session, &builder, "<number>", Some("42"));
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    assert_eq!(builder.get("question"), Some(&Json::Null));
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    let first = file.find("$first = 1").unwrap();
    let edited = file.find("$count: list<number> = [42]").unwrap();
    let last = file.find("$last = 5").unwrap();
    assert!(first < edited && edited < last, "declaration order changed: {file}");
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    assert!(applied.get("lines").unwrap().get(target).is_some(), "the entry identity was lost");
}

#[test]
fn authoring_declaration_builder_rebuilds_ranged_parameter_with_same_type_and_new_default() {
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![(
            "templates/field.dsn",
            text(
                "thing field\n  structure.template: true\n  structure.parameters: { $steps: number range \"2..8\" = 2, $label: text = \"Keep\" }\n",
            ),
        )],
    ));
    let builder = builder_start(&mut session, "templates/field.dsn#field@structure.parameters:$steps");
    let builder = builder_answer(&mut session, &builder, "number", None);
    let builder = builder_answer(&mut session, &builder, "add default", None);
    assert!(
        builder_choice_labels(&builder).contains(&"<number>".to_string()),
        "the native range witness was ignored"
    );
    let builder = builder_answer(&mut session, &builder, "<number>", Some("5"));
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "templates/field.dsn");
    assert!(file.contains("$steps: number range \"2..8\" = 5"), "{file}");
    assert!(file.contains("$label: text = \"Keep\""), "{file}");
}

#[test]
fn authoring_declaration_builder_preserves_selected_entry_write_scope() {
    let mut session = Session::new();
    let page = PAGE.replace(
        "  structure.screen: true",
        "  state.local: { $count = 3, $spare = 4 }\n  structure.screen: true",
    );
    let target = "pages/home.dsn#home@state.local:$count";
    result(&open_scoped(
        &mut session,
        work_scope("selection", Some(&[target]), Some(&[])),
        vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))],
    ));
    let builder = builder_start(&mut session, target);
    let revision = session.revision().unwrap();
    let denied = call(
        &mut session,
        "builder-start",
        vec![
            ("expected_revision", text(&revision)),
            ("target", text("pages/home.dsn#home@state.local:$spare")),
        ],
    );
    assert_eq!(code(&denied), "command-refused");
    let builder = builder_answer(&mut session, &builder, "number", None);
    let builder = builder_answer(&mut session, &builder, "add default", None);
    let builder = builder_answer(&mut session, &builder, "<number>", Some("9"));
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let preview = finish_call_preview(&mut session, &builder);
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    let file = source(&applied, "pages/home.dsn");
    assert!(file.contains("$count: number = 9"), "{file}");
    assert!(file.contains("$spare = 4"), "{file}");
}

#[test]
fn authoring_persistence_draft_keys_reserve_pending_explicit_entries() {
    let mut session = open_reference_operands("$first = 1, $second = 2", "");
    let builder = builder_start(&mut session, "pages/home.dsn#home@state.persistence");
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "first", None);
    let builder = builder_answer(&mut session, &builder, "edit key", None);
    let builder = builder_answer(&mut session, &builder, "<text>", Some("second"));
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    assert!(
        builder_choice_labels(&builder).contains(&"add entry".to_string()),
        "the pending explicit key hid the next valid entry"
    );
    let builder = builder_answer(&mut session, &builder, "add entry", None);
    let builder = builder_answer(&mut session, &builder, "second", None);
    let builder = builder_answer(&mut session, &builder, "finish entry", None);
    let builder = builder_answer(&mut session, &builder, "finish", None);
    let preview = finish_call_preview(&mut session, &builder);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("$first key \"second\""), "{file}");
    assert!(file.contains("$second key \"second-2\""), "{file}");
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    let mut reopened = Session::new();
    result(&call(&mut reopened, "open", vec![("files", applied.get("files").unwrap().clone())]));
    reference_fixture_clean(&mut reopened);
}

#[test]
fn authoring_capabilities_discover_the_registered_native_value_builder() {
    let mut session = Session::new();
    let response = call(&mut session, "capabilities", Vec::new());
    let capability = result(&response).get("native_value_builder");
    assert!(capability.is_some(), "native language builder capability was not published");
    let capability = capability.unwrap();
    assert_eq!(capability.get("function"), Some(&text("value-builder")));
    assert_eq!(capability.get("state_owner"), Some(&text("immutable-document")));
    assert_eq!(capability.get("finish"), Some(&text("ordinary-command")));
    let Some(Json::Array(operations)) = capability.get("operations") else { panic!("no operations") };
    for operation in
        ["start", "answer", "references", "reference-operation", "use-reference", "finish", "close"]
    {
        assert!(operations.contains(&text(operation)), "missing {operation}");
    }
    assert!(crate::schema::function("value-builder").is_some());
}

fn folded_bind_alias_check(states: &str, left: &str, right: &str) -> Json {
    let page = format!(
        "page home\nthing home\n  structure.screen: true\n  state.local: {{ {states} }}\n\n  thing field\n    structure.instance: pair\n    left: {left}\n    right: {right}\n",
    );
    let mut session = Session::new();
    let opened = call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(&page)),
                (
                    "templates/pair.dsn",
                    text(
                        "thing pair\n  structure.template: true\n  structure.parameters: { $left: bind any, $right: bind any }\n",
                    ),
                ),
            ]),
        )],
    );
    result(&opened);
    let check = call(&mut session, "check", Vec::new());
    result(&check).clone()
}

#[test]
fn authoring_check_rejects_bind_indices_with_the_same_native_constant_result() {
    let checked =
        folded_bind_alias_check("$items: list<text> = [\"A\", \"B\"]", "$items[0]", "$items[0 + 0]");
    assert!(
        list(&checked, "diagnostics").iter().any(|d| d.get("code") == Some(&text("D1103"))),
        "{checked:#?}"
    );
    let distinct =
        folded_bind_alias_check("$items: list<text> = [\"A\", \"B\"]", "$items[0]", "$items[1 + 0]");
    assert!(list(&distinct, "diagnostics").is_empty(), "{distinct:#?}");
}

#[test]
fn authoring_check_rejects_bind_member_and_folded_text_index_aliases() {
    let checked = folded_bind_alias_check(
        "$values: map<text> = { key: \"A\", other: \"B\" }",
        "$values.key",
        "$values[trim(\" key \")]",
    );
    assert!(
        list(&checked, "diagnostics").iter().any(|d| d.get("code") == Some(&text("D1103"))),
        "{checked:#?}"
    );
    let distinct = folded_bind_alias_check(
        "$values: map<text> = { key: \"A\", other: \"B\" }",
        "$values.key",
        "$values[trim(\" other \")]",
    );
    assert!(list(&distinct, "diagnostics").is_empty(), "{distinct:#?}");
}

#[test]
fn authoring_check_rejects_bind_selectors_with_equivalent_constant_operands() {
    let checked = folded_bind_alias_check(
        "$rows: list<{ key: number, value: text }> = [{ key: 1, value: \"A\" }, { key: 2, value: \"B\" }]",
        "$rows[key: 1].value",
        "$rows[key: 0 + 1].value",
    );
    assert!(
        list(&checked, "diagnostics").iter().any(|d| d.get("code") == Some(&text("D1103"))),
        "{checked:#?}"
    );
    let distinct = folded_bind_alias_check(
        "$rows: list<{ key: number, value: text }> = [{ key: 1, value: \"A\" }, { key: 2, value: \"B\" }]",
        "$rows[key: 1].value",
        "$rows[key: 1 + 1].value",
    );
    assert!(list(&distinct, "diagnostics").is_empty(), "{distinct:#?}");
}

#[test]
fn authoring_time_argument_without_an_authored_seed_uses_native_construction_proofs() {
    let page = format!("{PAGE}\n  thing clock\n    structure.instance: clock\n");
    let mut session = Session::new();
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(&page)),
                (
                    "templates/clock.dsn",
                    text(
                        "thing clock\n  structure.template: true\n  structure.parameters: { $value: time }\n",
                    ),
                ),
            ]),
        )],
    ));
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/clock@value");
    let nav = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    let operand = begin_call_operation(&mut session, &builder, &nav, "time");
    let operand = builder_answer(&mut session, &operand, "<text>", Some("2026-10-28T12:30:00Z"));
    let complete = result(&use_reference(&mut session, &operand, Json::Array(Vec::new()))).clone();
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &complete);
    let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
    assert!(file.contains("value: time(\"2026-10-28T12:30:00Z\")"), "{file}");
    assert!(!file.contains("1970-01-01"), "private zero witness leaked into authored source");
    result(&apply_proposal(&mut session, &preview));
    reference_fixture_clean(&mut session);
}

#[test]
fn authoring_keyed_copy_readouts_use_authored_dynamic_keys_and_react_in_engine() {
    use crate::base::archive::{Archive, Entry};
    use desen_frame::{Input, InputKind, KeyInput, KeyPhase, Launch, Load, Message, MessageBody, Modifiers};
    let page = PAGE.replace("  structure.screen: true", "  state.local: { $key = \"a\", $items: list<{ id: text, label: text }> = [{ id: \"a\", label: \"First\" }, { id: \"b\", label: \"Second\" }] }\n  state.derived: { $read = @field.content.text.value }\n  interaction.keyboard.key(\"n\"): set $key = \"b\"\n  structure.screen: true")
        + "\n  thing row\n    structure.each: $items as $row key $row.id\n    state.derived: { $label = $row.label }\n\n  thing field\n    structure.instance: field\n";
    let mut session = Session::new();
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(&page)),
                (
                    "templates/field.dsn",
                    text(
                        "thing field\n  structure.template: true\n  structure.parameters: { $value: text? }\n  content.text.value: $value ?? \"Missing\"\n",
                    ),
                ),
            ]),
        )],
    ));
    reference_fixture_clean(&mut session);
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/field@value");
    let nav = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    let operand = begin_call_operation(&mut session, &builder, &nav, "@row");
    assert_eq!(operand.get("question").unwrap().get("expected"), Some(&text("any")));
    let ready = builder_answer(&mut session, &operand, "$key", None);
    let nav = builder_references(&mut session, &ready, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("@row[$key]")));
    assert!(!has_argument_extension(&nav), "native copy key arity cannot be extended");
    let path = reference_path(&nav, "@row[$key].$label");
    let readout = builder_references(&mut session, &ready, path.clone());
    assert_eq!(readout.get("current").unwrap().get("type"), Some(&text("text?")));
    assert_eq!(readout.get("current").unwrap().get("writable"), Some(&Json::Null));
    let complete = result(&use_reference(&mut session, &ready, path)).clone();
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &complete);
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    assert!(source(&applied, "pages/home.dsn").contains("value: @row[$key].$label"));
    reference_fixture_clean(&mut session);
    let Json::Object(files) = applied.get("files").unwrap() else { panic!("no files") };
    let entries = files
        .iter()
        .map(|(path, value)| {
            let Json::String(source) = value else { panic!("fixture has text only") };
            Entry { path: path.to_string(), bytes: source.as_bytes().to_vec() }
        })
        .collect();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = crate::engine::Engine::new();
    let crate::engine::Reply::Load(loaded) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("no load")
    };
    assert!(loaded.ok, "{:#?}", loaded.diagnostics);
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: crate::engine::default_environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let crate::engine::Reply::Tick(out) = engine.send(Message { t: 3.0, body: MessageBody::Tick }) else {
        panic!("no tick")
    };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    assert_eq!(engine.state("screens/home.dsn#home", "read"), Some(Value::text("First")));
    engine.send(Message {
        t: 10.0,
        body: MessageBody::Input(Input {
            id: 1,
            kind: InputKind::Key(KeyInput {
                kind: KeyPhase::Down,
                key: "n".into(),
                physical: "n".into(),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }),
        }),
    });
    let crate::engine::Reply::Tick(out) = engine.send(Message { t: 11.0, body: MessageBody::Tick }) else {
        panic!("no tick")
    };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    assert_eq!(engine.state("screens/home.dsn#home", "read"), Some(Value::text("Second")));
}

#[test]
fn authoring_nested_copy_lookup_requires_each_native_crossed_key_in_order() {
    let page = format!(
        "{PAGE}\n  thing group\n    structure.each: [{{ id: \"g\", rows: [{{ id: \"r\", label: \"Nested\" }}] }}] as $group key $group.id\n\n    thing leaf\n      structure.each: $group.rows as $row key $row.id\n      state.derived: {{ $label = $row.label }}\n\n  thing field\n    structure.instance: field\n"
    );
    let mut session = Session::new();
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(&page)),
                (
                    "templates/field.dsn",
                    text(
                        "thing field\n  structure.template: true\n  structure.parameters: { $value: text? }\n",
                    ),
                ),
            ]),
        )],
    ));
    reference_fixture_clean(&mut session);
    let builder = builder_start(&mut session, "pages/home.dsn#home/field@value");
    let nav = builder_references(&mut session, &builder, Json::Array(Vec::new()));
    let operand = begin_call_operation(&mut session, &builder, &nav, "@leaf");
    let first = builder_answer(&mut session, &operand, "<text>", Some("g"));
    assert_eq!(first.get("navigation").unwrap().get("kind"), Some(&text("operand")));
    let revision = session.revision().unwrap();
    let unfinished = call(
        &mut session,
        "builder-finish",
        vec![("expected_revision", text(&revision)), ("builder", first.get("builder").unwrap().clone())],
    );
    assert_eq!(code(&unfinished), "command-refused");
    let ready = builder_answer(&mut session, &first, "<text>", Some("r"));
    let nav = builder_references(&mut session, &ready, Json::Array(Vec::new()));
    assert_eq!(nav.get("current").unwrap().get("label"), Some(&text("@leaf[\"g\"][\"r\"]")));
    assert!(!has_argument_extension(&nav));
    let path = reference_path(&nav, "@leaf[\"g\"][\"r\"].$label");
    let complete = result(&use_reference(&mut session, &ready, path)).clone();
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn")
            .contains("value: @leaf[\"g\"][\"r\"].$label")
    );
}

fn primitive_argument_session(ty: &str, example: &str) -> Session {
    let page = format!("{PAGE}\n  thing field\n    structure.instance: primitive\n");
    let mut session = Session::new();
    result(&call(
        &mut session,
        "open",
        vec![(
            "files",
            object(vec![
                ("package.dsn", text(MANIFEST)),
                ("pages/home.dsn", text(&page)),
                (
                    "templates/primitive.dsn",
                    text(&format!(
                        "thing primitive\n  structure.template: true\n  structure.parameters: {{ $value: {ty} }}\n  structure.example: {{ value: {example} }}\n"
                    )),
                ),
            ]),
        )],
    ));
    session
}

fn reject_primitive_literal(session: &mut Session, builder: &Json, label: &str, literal: &str) {
    let Some(Json::Array(choices)) = builder.get("question").unwrap().get("choices") else {
        panic!("no choices")
    };
    let choice = choices.iter().find(|choice| choice.get("label") == Some(&text(label))).unwrap();
    let revision = session.revision().unwrap();
    let response = call(
        session,
        "builder-answer",
        vec![
            ("expected_revision", text(&revision)),
            ("builder", builder.get("builder").unwrap().clone()),
            ("choice", choice.get("id").unwrap().clone()),
            ("text", text(literal)),
        ],
    );
    assert_eq!(code(&response), "command-refused");
}

#[test]
fn authoring_free_symbol_literals_are_typed_inputs_without_source_escape() {
    let mut session = primitive_argument_session("symbol", "active");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/field@value");
    assert!(builder_choice_labels(&builder).contains(&"<symbol>".to_string()));
    reject_primitive_literal(&mut session, &builder, "<symbol>", "trim(\"code\")");
    let complete = builder_answer(&mut session, &builder, "<symbol>", Some("active"));
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &complete);
    assert!(source(preview.get("snapshot").unwrap(), "pages/home.dsn").contains("value: active"));
    result(&apply_proposal(&mut session, &preview));
    reference_fixture_clean(&mut session);
}

#[test]
fn authoring_path_literals_use_native_schema_validation_and_preserve_refused_state() {
    let mut session = primitive_argument_session("path", "geometry.size.width");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/field@value");
    assert!(builder_choice_labels(&builder).contains(&"<path>".to_string()));
    reject_primitive_literal(&mut session, &builder, "<path>", "invented.missing.path");
    reject_primitive_literal(&mut session, &builder, "<path>", "1 + 2");
    let complete = builder_answer(&mut session, &builder, "<path>", Some("geometry.size.width"));
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &complete);
    assert!(
        source(preview.get("snapshot").unwrap(), "pages/home.dsn").contains("value: geometry.size.width")
    );
    result(&apply_proposal(&mut session, &preview));
    reference_fixture_clean(&mut session);
}

#[test]
fn authoring_single_segment_path_uses_native_catalog_and_retains_refused_answers() {
    let mut session = primitive_argument_session("path", "geometry.size.width");
    let original = session.document().unwrap().clone();
    let builder = builder_start(&mut session, "pages/home.dsn#home/field@value");
    assert!(builder_choice_labels(&builder).contains(&"<path>".to_string()));
    for literal in ["not_a_schema_root", "géometry", "geometry.size.width + 1"] {
        reject_primitive_literal(&mut session, &builder, "<path>", literal);
    }
    let ready = builder_answer(&mut session, &builder, "<path>", Some("geometry"));
    assert!(session.document().unwrap().same(&original));
    let preview = finish_call_preview(&mut session, &ready);
    assert!(source(preview.get("snapshot").unwrap(), "pages/home.dsn").contains("value: geometry"));
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    let mut reopened = Session::new();
    result(&call(&mut reopened, "open", vec![("files", applied.get("files").unwrap().clone())]));
    reference_fixture_clean(&mut reopened);
}

#[test]
fn authoring_generated_persistence_keys_fit_native_limits_and_preserve_explicit_keys() {
    for (name_length, explicit) in [(64, None), (65, None), (64, Some("authored.keep"))] {
        let name = "a".repeat(name_length);
        let occupied_base = "a".repeat(64);
        let occupied_numbered = (2..10).map(|n| format!("{}-{n}", "a".repeat(62))).collect::<Vec<_>>();
        let mut keys = vec![occupied_base];
        keys.extend(occupied_numbered);
        let locals = (0..keys.len()).map(|i| format!("$reserved{i} = 0")).collect::<Vec<_>>().join(", ");
        let persistence = keys
            .iter()
            .enumerate()
            .map(|(i, key)| format!("$reserved{i} key \"{key}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let mut page = PAGE.replace(
            "  structure.screen: true",
            &format!("  state.local: {{ ${name} = 1 }}\n  structure.screen: true"),
        );
        page.push_str(&format!(
            "\n  thing reserved\n    state.local: {{ {locals} }}\n    state.persistence: {{ {persistence} }}\n"
        ));
        let mut session = Session::new();
        result(&call(
            &mut session,
            "open",
            vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))]))],
        ));
        reference_fixture_clean(&mut session);
        let original = session.document().unwrap().clone();
        let builder = builder_start(&mut session, "pages/home.dsn#home@state.persistence");
        let builder = builder_answer(&mut session, &builder, "add entry", None);
        let builder = builder_answer(&mut session, &builder, &name, None);
        let builder = if let Some(key) = explicit {
            let pending = builder_answer(&mut session, &builder, "edit key", None);
            for invalid in ["clé".to_string(), "z".repeat(65)] {
                reject_primitive_literal(&mut session, &pending, "<text>", &invalid);
            }
            builder_answer(&mut session, &pending, "<text>", Some(key))
        } else {
            builder
        };
        let builder = builder_answer(&mut session, &builder, "finish entry", None);
        let builder = builder_answer(&mut session, &builder, "finish", None);
        assert!(session.document().unwrap().same(&original));
        let preview = finish_call_preview(&mut session, &builder);
        let file = source(preview.get("snapshot").unwrap(), "pages/home.dsn");
        let expected = explicit.map(str::to_string).unwrap_or_else(|| format!("{}-10", "a".repeat(61)));
        assert!(file.contains(&format!("${name} key \"{expected}\"")), "{file}");
        assert!(expected.len() <= 64 && expected.is_ascii());
        for key in &keys {
            assert!(file.contains(&format!("key \"{key}\"")), "a different owner's key changed: {file}");
        }
        let applied = result(&apply_proposal(&mut session, &preview)).clone();
        let mut reopened = Session::new();
        result(&call(&mut reopened, "open", vec![("files", applied.get("files").unwrap().clone())]));
        reference_fixture_clean(&mut reopened);
    }
}

fn a2_shared_session_files() -> Vec<(&'static str, Json)> {
    vec![
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(PAGE)),
        (
            "variables/color.dsn",
            text(
                "variables color: color\n  mode scheme: light | dark\n  primary\n    light: #FFFFFF\n    dark: #000000\n",
            ),
        ),
        (
            "variables/space.dsn",
            text(
                "variables space: number\n  mode scheme: light | dark\n  primary\n    light: 4\n    dark: 8\n",
            ),
        ),
    ]
}
fn a2_shared_session() -> Session {
    let mut session = Session::new();
    let opened = call(&mut session, "open", vec![("files", object(a2_shared_session_files()))]);
    result(&opened);
    session
}
fn a2_session_axis() -> Json {
    rename("variables/color.dsn#color/axis", "theme")
}
fn a2_session_mode() -> Json {
    rename("variables/color.dsn#color/axis/mode:dark", "night")
}
fn a2_session_rename_capability() {
    let mut session = a2_shared_session();
    let changed = edit(&mut session, "apply", vec![a2_session_axis()]);
    assert_eq!(
        changed.get("ok"),
        Some(&Json::Bool(true)),
        "BASE rename capability boundary: {}",
        changed.to_text()
    );
    // A declaration-only adapter can pass the first assertion; this second
    // native Session source assertion is the deeper shared-owner boundary.
    assert!(source(result(&changed), "variables/space.dsn").contains("mode theme:"));
}

#[test]
fn authoring_shared_axis_rename_refuses_second_collection_outside_narrow_work_scope() {
    a2_session_rename_capability();
    let mut session = Session::new();
    let scope = work_scope("selection", Some(&["variables/color.dsn#color"]), Some(&[]));
    let opened = open_scoped(&mut session, scope, a2_shared_session_files());
    result(&opened);
    let revision = session.revision().unwrap();
    let before = session.document().unwrap().clone();
    for method in ["preview", "apply"] {
        let refused = edit(&mut session, method, vec![a2_session_axis()]);
        let findings = out_of_scope(&refused);
        assert!(
            findings.iter().any(|(_, identity)| identity.starts_with("variables/space.dsn#space")),
            "{}",
            refused.to_text()
        );
        assert_eq!(session.revision().as_deref(), Some(revision.as_str()));
        assert_eq!(session.document(), Some(&before));
    }
}

#[test]
fn authoring_shared_mode_rename_refusal_preserves_revision_document_and_context() {
    a2_session_rename_capability();
    let mut session = a2_shared_session();
    let selected = edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("pages/home.dsn#home/title"))])],
    );
    result(&selected);
    let before = result(&call(&mut session, "inspect", Vec::new())).clone();
    let revision = session.revision().unwrap();
    let collision = rename("variables/color.dsn#color/axis/mode:dark", "light");
    for method in ["preview", "apply"] {
        let refused = edit(&mut session, method, vec![collision.clone()]);
        assert_eq!(code(&refused), "command-refused");
        assert_eq!(session.revision().as_deref(), Some(revision.as_str()));
        let after = result(&call(&mut session, "inspect", Vec::new())).clone();
        for field in ["files", "page", "selection"] {
            assert_eq!(after.get(field), before.get(field), "{field}");
        }
    }
}

#[test]
fn authoring_shared_mode_rename_preserves_selected_mode_row_identity_through_preview_apply() {
    // Exercise the real envelope on existing BASE-supported Thing behavior.
    // This prefix passes before the new rename-capability assertion on BASE.
    let mut prefix = a2_shared_session();
    let selected = edit(
        &mut prefix,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("pages/home.dsn#home/title"))])],
    );
    result(&selected);
    let prefix_revision = prefix.revision().unwrap();
    let prefix_preview = edit(
        &mut prefix,
        "preview",
        vec![set("pages/home.dsn#home/title@content.text.value", text("Envelope prefix"))],
    );
    let prefix_preview = result(&prefix_preview);
    assert!(prefix_preview.get("proposal").is_some());
    let prefix_snapshot = prefix_preview.get("snapshot").expect("preview returns {proposal,snapshot}");
    assert_eq!(prefix_snapshot.get("selection"), Some(&text("pages/home.dsn#home/title")));
    assert!(source(prefix_snapshot, "pages/home.dsn").contains("Envelope prefix"));
    assert_eq!(prefix.revision().as_deref(), Some(prefix_revision.as_str()));
    a2_session_rename_capability();
    let mut session = a2_shared_session();
    let revision = session.revision().unwrap();
    let old = "variables/color.dsn#color/entry:primary/mode:dark";
    let new = "variables/color.dsn#color/entry:primary/mode:night";
    let preview = call(
        &mut session,
        "preview",
        vec![
            ("expected_revision", text(&revision)),
            ("commands", Json::Array(vec![a2_session_mode()])),
            ("selection", text(old)),
        ],
    );
    let preview = result(&preview);
    let snapshot = preview.get("snapshot").expect("real Session preview envelope contains snapshot");
    assert!(snapshot.get("files").is_some() && snapshot.get("lines").is_some());
    // Existing editor/run::selected only accepts ThingRef, so packet11 alone
    // still fails HERE even when mode rename and IdentityMap are correct.
    // This is a required generic selection-owner gap, not runtime evidence.
    assert_eq!(snapshot.get("selection"), Some(&text(new)));
    assert_eq!(session.revision().as_deref(), Some(revision.as_str()));
    let proposal = preview.get("proposal").unwrap().clone();
    let accepted =
        call(&mut session, "apply", vec![("expected_revision", text(&revision)), ("proposal", proposal)]);
    let accepted = result(&accepted);
    assert_eq!(accepted.get("selection"), Some(&text(new)));
    assert!(accepted.get("lines").unwrap().get(new).is_some());
    assert!(accepted.get("lines").unwrap().get(old).is_none());
}

#[test]
fn authoring_native_source_selection_follows_generic_type_ancestor_and_journal_context() {
    let mut session = Session::new();
    let opened = open(&mut session, vec![("types.dsn", text("type Draft\n  id: text\n  title: text\n"))]);
    result(&opened);
    let selected = edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("types.dsn#type:Draft/field:id"))])],
    );
    assert_eq!(
        selected.get("ok"),
        Some(&Json::Bool(true)),
        "BASE generic source selection is missing: {}",
        selected.to_text()
    );
    assert_eq!(result(&selected).get("selection"), Some(&text("types.dsn#type:Draft/field:id")));
    let renamed = edit(&mut session, "apply", vec![rename("types.dsn#type:Draft", "Receipt")]);
    assert_eq!(result(&renamed).get("selection"), Some(&text("types.dsn#type:Receipt/field:id")));
    let before = source(result(&renamed), "types.dsn");
    assert!(before.contains("type Receipt"));
    let removed = edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("remove")), ("target", text("types.dsn#type:Receipt/field:id"))])],
    );
    assert_eq!(result(&removed).get("selection"), Some(&Json::Null));
    assert!(source(result(&removed), "types.dsn").contains("title: text"));
    let change = call(&mut session, "change-set", Vec::new());
    result(&change);
}

#[test]
fn authoring_native_source_selection_refuses_absent_structural_rows_without_state_change() {
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    let selected = edit(
        &mut session,
        "apply",
        vec![object(vec![
            ("op", text("select")),
            ("target", text("pages/home.dsn#home/title@content.text.value")),
        ])],
    );
    assert_eq!(
        selected.get("ok"),
        Some(&Json::Bool(true)),
        "BASE generic row selection is missing: {}",
        selected.to_text()
    );
    let revision = session.revision().unwrap();
    let before = result(&call(&mut session, "inspect", Vec::new())).clone();
    for target in [
        "pages/home.dsn#page:home@placements",
        "pages/home.dsn#home/title@appearance.fill.color",
        "types.dsn#type:Missing",
    ] {
        let refused =
            edit(&mut session, "apply", vec![object(vec![("op", text("select")), ("target", text(target))])]);
        assert_eq!(code(&refused), "command-refused");
        assert_eq!(session.revision().as_deref(), Some(revision.as_str()));
        let after = result(&call(&mut session, "inspect", Vec::new())).clone();
        for field in ["files", "page", "selection"] {
            assert_eq!(after.get(field), before.get(field));
        }
    }
}

#[test]
fn authoring_native_source_selection_tracks_row_rename_in_an_atomic_transaction() {
    let mut session = Session::new();
    result(&open(&mut session, vec![("types.dsn", text("type Draft\n  id: text\n"))]));
    let changed = edit(
        &mut session,
        "apply",
        vec![
            object(vec![("op", text("select")), ("target", text("types.dsn#type:Draft/field:id"))]),
            rename("types.dsn#type:Draft", "Receipt"),
            object(vec![("op", text("select")), ("target", text("types.dsn#type:Receipt/field:id"))]),
        ],
    );
    assert_eq!(
        changed.get("ok"),
        Some(&Json::Bool(true)),
        "BASE cannot select an authored row: {}",
        changed.to_text()
    );
    assert_eq!(result(&changed).get("selection"), Some(&text("types.dsn#type:Receipt/field:id")));
    // The post-edit per-file identity index must belong to the new document.
    let refused = edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("types.dsn#type:Draft/field:id"))])],
    );
    assert_eq!(code(&refused), "command-refused");
    assert_eq!(
        result(&call(&mut session, "inspect", Vec::new())).get("selection"),
        Some(&text("types.dsn#type:Receipt/field:id"))
    );
}

#[test]
fn authoring_source_template_row_options_use_the_selected_file_owner() {
    let mut session = Session::new();
    result(&open(
        &mut session,
        vec![(
            "templates/card.dsn",
            text(
                "thing card\n  content.text.value: \"Card\"\n  structure.template: true\n\n  thing label\n    content.text.value: \"Label\"\n",
            ),
        )],
    ));
    // Native existing Thing context prefix, independent of the new row support.
    result(&edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("templates/card.dsn#card"))])],
    ));
    let before = offered(&mut session, vec![("name", text("add-placement"))]);
    assert!(before.iter().any(|s| s.contains("templates/card.dsn#card")));
    let changed = edit(
        &mut session,
        "apply",
        vec![object(vec![
            ("op", text("select")),
            ("target", text("templates/card.dsn#card@content.text.value")),
        ])],
    );
    assert_eq!(
        changed.get("ok"),
        Some(&Json::Bool(true)),
        "BASE source selection boundary: {}",
        changed.to_text()
    );
    assert_eq!(result(&changed).get("page"), Some(&text("pages/home.dsn")));
    let choices = offered(&mut session, vec![("name", text("add-placement"))]);
    assert!(choices.iter().any(|s| s.contains("templates/card.dsn#card")));
    assert!(
        choices.iter().all(|s| !s.contains("pages/home.dsn")),
        "source owner leaked home options: {choices:?}"
    );
    let targets = offered(&mut session, vec![("name", text("move-target"))]);
    assert!(targets.contains("templates/card.dsn#card/label"));
    assert!(targets.iter().all(|s| s.starts_with("templates/card.dsn#")));
    let all = offered(&mut session, vec![("name", text("select-target"))]);
    assert!(all.contains("templates/card.dsn#card/label@content.text.value"));
    assert!(
        !all.contains("templates/card.dsn#card@content.text.value"),
        "unchanged selection is not an option"
    );
    assert!(!all.contains("templates/card.dsn#card@appearance.fill.color"));
}
#[test]
fn authoring_source_index_keeps_noted_empty_placements_and_its_real_line() {
    let page = "page home\n  // Designer placement note.\n  placements: {}\n\nthing home\n  structure.screen: true\n";
    let mut session = Session::new();
    let opened = call(
        &mut session,
        "open",
        vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(page))]))],
    );
    let snapshot = result(&opened);
    assert!(source(snapshot, "pages/home.dsn").contains("placements: {}"));
    let identity = "pages/home.dsn#page:home@placements";
    assert!(snapshot.get("lines").unwrap().get(identity).is_some(), "existing printer line prefix");
    let changed =
        edit(&mut session, "apply", vec![object(vec![("op", text("select")), ("target", text(identity))])]);
    assert_eq!(
        changed.get("ok"),
        Some(&Json::Bool(true)),
        "BASE authored node selection boundary: {}",
        changed.to_text()
    );
    assert_eq!(result(&changed).get("selection"), Some(&text(identity)));
    assert_eq!(
        result(&changed).get("lines").unwrap().get(identity),
        snapshot.get("lines").unwrap().get(identity)
    );
    assert!(!offered(&mut session, vec![("name", text("select-target"))]).contains(identity));
    result(&edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("pages/home.dsn#home"))])],
    ));
    assert!(offered(&mut session, vec![("name", text("select-target"))]).contains(identity));
}
#[test]
fn authoring_source_discovery_indexes_only_written_repeat_aliases() {
    let page = format!(
        "{PAGE}\n  thing row\n    content.text.value: $row\n    structure.each: [\"a\", \"b\"] as $row, $i\n\n  thing implicit\n    content.text.value: $item\n    structure.each: [\"x\"]\n"
    );
    let mut session = Session::new();
    let opened = call(
        &mut session,
        "open",
        vec![("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(&page))]))],
    );
    result(&opened);
    // Existing Thing select is a native semantic prefix, not a mock envelope.
    result(&edit(
        &mut session,
        "apply",
        vec![object(vec![("op", text("select")), ("target", text("pages/home.dsn#home/row"))])],
    ));
    let targets = offered(&mut session, vec![("name", text("select-target"))]);
    for name in ["$row", "$i"] {
        let id = format!("pages/home.dsn#home/row@structure.each:{name}");
        assert!(targets.contains(&id), "BASE authored-alias discovery boundary: {targets:?}");
        let selected =
            edit(&mut session, "apply", vec![object(vec![("op", text("select")), ("target", text(&id))])]);
        assert_eq!(result(&selected).get("selection"), Some(&text(&id)));
        assert!(result(&selected).get("lines").unwrap().get(&id).is_some());
    }
    for name in ["$item", "$index"] {
        let id = format!("pages/home.dsn#home/implicit@structure.each:{name}");
        assert!(!targets.contains(&id));
        let refused =
            edit(&mut session, "apply", vec![object(vec![("op", text("select")), ("target", text(&id))])]);
        assert_eq!(code(&refused), "command-refused");
    }
}

#[path = "asset_import_tests.rs"]
mod asset_import;

// A1_PACKET21_RUNTIME_ALIAS_TESTS_BEGIN
// These tests use the existing Session/archive/Engine public boundaries. They
// do not prescribe a new runtime error code for a converged bind target.
fn bind_alias_runtime_engine(
    states: &str,
    types: Option<&str>,
    arguments: [&str; 2],
    observed: [&str; 2],
    transitions: [&str; 2],
    forwarded: bool,
) -> (crate::engine::Engine, &'static str) {
    let [left, right] = arguments;
    let [first, second] = observed;
    let [converge, separate] = transitions;
    use crate::base::archive::{Archive, Entry};
    use desen_frame::{Launch, Load, Message, MessageBody};
    let leaf = "thing edit-pair\n  geometry.size: 32\n  accessibility.label: \"Edit values\"\n  interaction.keyboard.key(\"l\"): set $left = 7\n  interaction.keyboard.key(\"r\"): set $right = 11\n  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n  structure.template: true\n  structure.parameters: { $left: bind number = 0, $right: bind number = 0 }\n";
    let bridge = "thing forwarder\n  structure.template: true\n  structure.parameters: { $left: bind number = 0, $right: bind number = 0 }\n\n  thing inner\n    left: $left\n    right: $right\n    structure.instance: edit-pair\n";
    let page = format!(
        "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  interaction.keyboard.key(\"c\"): {converge}\n  interaction.keyboard.key(\"d\"): {separate}\n  state.local: {{ {states} }}\n  state.derived: {{ $observed_first = {first}, $observed_second = {second} }}\n  structure.screen: true\n\n  thing widget\n    left: {left}\n    right: {right}\n    structure.instance: {}\n",
        if forwarded { "forwarder" } else { "edit-pair" },
    );
    let mut files = vec![
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(&page)),
        ("templates/edit-pair.dsn", text(leaf)),
    ];
    if forwarded {
        files.push(("templates/forwarder.dsn", text(bridge)));
    }
    if let Some(types) = types {
        files.push(("types.dsn", text(types)));
    }
    let mut session = Session::new();
    let opened = call(&mut session, "open", vec![("files", object(files))]);
    let snapshot = result(&opened);
    reference_fixture_clean(&mut session);
    let Json::Object(files) = snapshot.get("files").unwrap() else { panic!("no fixture files") };
    let entries = files
        .iter()
        .map(|(path, value)| {
            let Json::String(source) = value else { panic!("fixture source is text") };
            Entry { path: path.to_string(), bytes: source.as_bytes().to_vec() }
        })
        .collect();
    let mut engine = crate::engine::Engine::new();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let crate::engine::Reply::Load(loaded) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("no native load result")
    };
    assert!(loaded.ok, "bind fixture did not load: {:#?}", loaded.diagnostics);
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: crate::engine::default_environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let crate::engine::Reply::Tick(out) = engine.send(Message { t: 3.0, body: MessageBody::Tick }) else {
        panic!("no native tick")
    };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    let target =
        if forwarded { "screens/home.dsn#home/widget/.inner" } else { "screens/home.dsn#home/widget" };
    assert!(engine.find(target).is_some(), "bind fixture target is not mounted");
    assert_eq!(engine.focused(), engine.find(target), "authored autofocus must route the real key input");
    (engine, target)
}

fn bind_alias_runtime_key(engine: &mut crate::engine::Engine, key: &str, turn: u64) -> Vec<String> {
    use desen_frame::{Input, InputKind, KeyInput, KeyPhase, Message, MessageBody, Modifiers};
    let time = 10.0 + turn as f64 * 10.0;
    for (offset, phase) in [(0_u32, KeyPhase::Down), (1_u32, KeyPhase::Up)] {
        engine.send(Message {
            t: time + f64::from(offset),
            body: MessageBody::Input(Input {
                id: turn * 2 + u64::from(offset),
                kind: InputKind::Key(KeyInput {
                    kind: phase,
                    key: key.into(),
                    physical: key.into(),
                    text: None,
                    repeat: false,
                    modifiers: Modifiers::default(),
                    clipboard: None,
                }),
            }),
        });
    }
    let crate::engine::Reply::Tick(out) = engine.send(Message { t: time + 2.0, body: MessageBody::Tick })
    else {
        panic!("no native tick")
    };
    out.diagnostics.iter().map(|diagnostic| format!("{diagnostic:?}")).collect()
}

fn assert_bind_alias_runtime_isolation(mut engine: crate::engine::Engine, target: &str) {
    let host = "screens/home.dsn#home";
    // Equal initial values at different physical locations do not alias.
    assert_eq!(engine.state(host, "observed_first"), Some(Value::Number(0.0)));
    assert_eq!(engine.state(host, "observed_second"), Some(Value::Number(0.0)));
    let diagnostics = bind_alias_runtime_key(&mut engine, "l", 1);
    assert!(diagnostics.is_empty(), "distinct bind targets must remain writable: {diagnostics:?}");
    assert_eq!(engine.state(host, "observed_first"), Some(Value::Number(7.0)));
    assert_eq!(engine.state(host, "observed_second"), Some(Value::Number(0.0)));
    let diagnostics = bind_alias_runtime_key(&mut engine, "c", 2);
    assert!(diagnostics.is_empty(), "changing a host selector must stay ordinary state: {diagnostics:?}");
    // Reads re-evaluate the host lvalue as required by03§4.3.6. This
    // confirms that the negative case really reached a converged target.
    assert_eq!(engine.state(target, "left"), Some(Value::Number(7.0)));
    assert_eq!(engine.state(target, "right"), Some(Value::Number(7.0)));
    let _collision_diagnostics = bind_alias_runtime_key(&mut engine, "r", 3);
    assert_eq!(
        engine.state(host, "observed_first"),
        Some(Value::Number(7.0)),
        "writing the converged right bind changed the left bind's host location (03§4.3.8)"
    );
    assert_eq!(engine.state(host, "observed_second"), Some(Value::Number(0.0)));
    let diagnostics = bind_alias_runtime_key(&mut engine, "d", 4);
    assert!(diagnostics.is_empty(), "separating targets must preserve the instance: {diagnostics:?}");
    assert_eq!(engine.focused(), engine.find(target));
    let diagnostics = bind_alias_runtime_key(&mut engine, "r", 5);
    assert!(diagnostics.is_empty(), "a separated bind target must be writable again: {diagnostics:?}");
    assert_eq!(engine.state(host, "observed_first"), Some(Value::Number(7.0)));
    assert_eq!(engine.state(host, "observed_second"), Some(Value::Number(11.0)));
}

#[test]
fn authoring_bind_runtime_map_keys_cannot_converge_and_change_another_parameter() {
    let (engine, target) = bind_alias_runtime_engine(
        "$values: map<number> = { a: 0, b: 0 }, $left_key = \"a\", $right_key = \"b\"",
        None,
        ["$values[$left_key]", "$values[$right_key]"],
        ["$values[\"a\"]", "$values[\"b\"]"],
        ["set $right_key = $left_key", "set $right_key = \"b\""],
        false,
    );
    assert_bind_alias_runtime_isolation(engine, target);
}

#[test]
fn authoring_bind_runtime_index_and_selector_compare_the_actual_location() {
    let (engine, target) = bind_alias_runtime_engine(
        "$rows: list<{ id: text, count: number }> = [{ id: \"a\", count: 0 }, { id: \"b\", count: 0 }], $slot = 0, $key = \"b\"",
        None,
        ["$rows[$slot].count", "$rows[id: $key].count"],
        ["$rows[0].count", "$rows[1].count"],
        ["set $key = \"a\"", "set $key = \"b\""],
        false,
    );
    assert_bind_alias_runtime_isolation(engine, target);
}

#[test]
fn authoring_bind_runtime_tree_selector_compares_the_actual_descendant_location() {
    let (engine, target) = bind_alias_runtime_engine(
        "$tree: Root = { children: [{ id: \"a\", count: 0, children: [] }, { id: \"b\", count: 0, children: [] }] }, $key = \"b\"",
        Some(
            "type Node\n  id: text\n  count: number\n  children: list<Node>\n\ntype Root\n  children: list<Node>\n",
        ),
        ["$tree.children[0].count", "$tree[tree id: $key].count"],
        ["$tree.children[0].count", "$tree.children[1].count"],
        ["set $key = \"a\"", "set $key = \"b\""],
        false,
    );
    assert_bind_alias_runtime_isolation(engine, target);
}

#[test]
fn authoring_bind_runtime_forwarded_arguments_keep_the_host_alias_boundary() {
    let (engine, target) = bind_alias_runtime_engine(
        "$values: map<number> = { a: 0, b: 0 }, $left_key = \"a\", $right_key = \"b\"",
        None,
        ["$values[$left_key]", "$values[$right_key]"],
        ["$values[\"a\"]", "$values[\"b\"]"],
        ["set $right_key = $left_key", "set $right_key = \"b\""],
        true,
    );
    assert_bind_alias_runtime_isolation(engine, target);
}

/// A length scope covers the size union but cannot supply its structural
/// symbols. The same native boundary still admits numeric lengths and
/// symbols for a collection whose own type contains those symbols.
#[test]
fn authoring_review_matches_literals_to_the_covering_token_type() {
    const PAGE: &str = "page home\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  state.local: { $wide: boolean = false }\n\n  thing plain\n    geometry.size: 20\n\n  thing fitted\n    geometry.size: 20\n\n  thing branch\n    geometry.size: 20\n\n  thing arm\n    geometry.size: 20\n";
    const SIZES: &str = "variables sizes: length\n  scope geometry.size\n  sm: 4\n";
    let files = |sizes: &str| {
        vec![
            ("package.dsn", text(MANIFEST)),
            ("pages/home.dsn", text(PAGE)),
            ("variables/sizes.dsn", text(sizes)),
        ]
    };
    let scoped = |session: &mut Session, sizes: &str| {
        result(&open_scoped(session, work_scope("existing", None, None), files(sizes)));
    };
    let literal_lines = |review: &Json| -> BTreeSet<String> {
        findings(review)
            .iter()
            .filter(|finding| finding.get("code") == Some(&text("token-literal")))
            .map(|finding| {
                assert_eq!(finding.get("blocking"), Some(&Json::Bool(true)), "{}", finding.to_text());
                word(finding.get("identity"))
            })
            .collect()
    };
    let mut session = Session::new();
    scoped(&mut session, SIZES);
    result(&edit(
        &mut session,
        "apply",
        vec![
            set("pages/home.dsn#home/plain@geometry.size", desen("fill")),
            remove("pages/home.dsn#home/fitted@geometry.size"),
            set("pages/home.dsn#home/fitted@geometry.size.width", desen("fit")),
            remove("pages/home.dsn#home/branch@geometry.size"),
            set("pages/home.dsn#home/branch@geometry.size.height", desen("$wide ? fill : fit")),
            remove("pages/home.dsn#home/arm@geometry.size"),
            set(
                "pages/home.dsn#home/arm@geometry.size.height",
                desen("match $wide { true: fill, false: fit }"),
            ),
        ],
    ));
    let structural = reviewed(&mut session);
    assert!(literal_lines(&structural).is_empty(), "{}", structural.to_text());

    result(&edit(
        &mut session,
        "apply",
        vec![
            set("pages/home.dsn#home/plain@geometry.size", desen("100%")),
            set("pages/home.dsn#home/fitted@geometry.size.width", desen("$wide ? fill : 40")),
            set(
                "pages/home.dsn#home/branch@geometry.size.height",
                desen("match $wide { true: 50, false: fit }"),
            ),
            set("pages/home.dsn#home/arm@geometry.size.height", desen("var(sizes.sm)")),
        ],
    ));
    let numeric = reviewed(&mut session);
    let expected: BTreeSet<String> = [
        "pages/home.dsn#home/plain@geometry.size",
        "pages/home.dsn#home/fitted@geometry.size.width",
        "pages/home.dsn#home/branch@geometry.size.height",
    ]
    .map(str::to_owned)
    .into_iter()
    .collect();
    assert_eq!(literal_lines(&numeric), expected, "{}", numeric.to_text());

    let mut symbolic = Session::new();
    scoped(&mut symbolic, "variables sizes: fill | fit\n  scope geometry.size\n  sm: fill\n");
    result(&edit(
        &mut symbolic,
        "apply",
        vec![set("pages/home.dsn#home/plain@geometry.size", desen("fill"))],
    ));
    let explicit_symbols = reviewed(&mut symbolic);
    assert_eq!(
        literal_lines(&explicit_symbols),
        ["pages/home.dsn#home/plain@geometry.size".to_owned()].into_iter().collect(),
        "{}",
        explicit_symbols.to_text()
    );

    let mut strict = Session::new();
    result(&call(&mut strict, "open", vec![("files", object(token_files(STRICT_RADIUS)))]));
    let refused = edit(
        &mut strict,
        "apply",
        vec![set("pages/home.dsn#home@appearance.border.radius", Json::Number(6.0))],
    );
    assert_eq!(code(&refused), "command-refused", "{}", refused.to_text());
}

#[test]
fn authoring_tree_callbacks_construct_literal_roots_without_visible_tree_bindings() {
    let mut session = open_reference_operands("$unrelated = 7", "");
    let original = session.document().unwrap().clone();
    let revision = session.revision().unwrap();
    let builder = builder_start(&mut session, "pages/home.dsn#home/title@content.text.value");
    let root = begin_json_callback(&mut session, &builder, "tree-map");
    assert_eq!(root.get("question").unwrap().get("expected"), Some(&text("any")));
    assert!(!builder_choice_labels(&root).iter().any(|label| label == "$unrelated"));
    let root = builder_answer(&mut session, &root, "record", None);
    let root = builder_answer(&mut session, &root, "<name>", Some("value"));
    let root = builder_answer(&mut session, &root, "<number>", Some("1"));
    assert!(
        !builder_choice_labels(&root).iter().any(|label| label == "finish"),
        "a finished root must have actual authored children"
    );
    let root = builder_answer(&mut session, &root, "add field", None);
    let root = builder_answer(&mut session, &root, "<name>", Some("children"));
    let child = builder_answer(&mut session, &root, "list", None);
    let child = builder_answer(&mut session, &child, "record", None);
    let child = builder_answer(&mut session, &child, "<name>", Some("value"));
    let child = builder_answer(&mut session, &child, "<number>", Some("2"));
    let child = builder_answer(&mut session, &child, "add field", None);
    let child = builder_answer(&mut session, &child, "<name>", Some("children"));
    let child = builder_answer(&mut session, &child, "[]", None);
    let children = builder_answer(&mut session, &child, "finish", None);
    let root = builder_answer(&mut session, &children, "finish", None);
    let callback = builder_answer(&mut session, &root, "finish", None);
    let body = builder_answer(&mut session, &callback, "lambda $x1", None);
    let body = builder_answer(&mut session, &body, "$x1", None);
    let nav = builder_references(&mut session, &body, Json::Array(Vec::new()));
    assert_eq!(
        nav.get("current").unwrap().get("label"),
        Some(&text("tree-map({ value: 1, children: [{ value: 2, children: [] }] }, $x1 -> $x1)"))
    );
    let complete = finish_json_callback(&mut session, &body);
    assert!(session.document().unwrap().same(&original));
    assert_eq!(session.revision().unwrap(), revision);
    let preview = finish_call_preview(&mut session, &complete);
    let snapshot = preview.get("snapshot").unwrap();
    let saved = source(snapshot, "pages/home.dsn");
    let (file, diagnostics) = crate::syntax::parse_file("pages/home.dsn", saved.as_bytes());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let Some(crate::syntax::document::File::Page(page)) = file else { panic!("saved page") };
    let title = page.tree("home").unwrap().things.iter().find(|thing| thing.name == "title").unwrap();
    let expected = crate::syntax::parse_expr(
        "format-json(tree-map({ value: 1, children: [{ value: 2, children: [] }] }, $x1 -> $x1))",
    )
    .unwrap();
    assert_eq!(title.property("content.text.value").unwrap().value, expected);
    let applied = result(&apply_proposal(&mut session, &preview)).clone();
    let mut reopened = Session::new();
    result(&call(&mut reopened, "open", vec![("files", applied.get("files").unwrap().clone())]));
    reference_fixture_clean(&mut reopened);
}
