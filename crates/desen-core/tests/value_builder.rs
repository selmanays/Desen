//! MVP 2 value construction through the editor's offered choices. Drafts
//! stay outside the document until their one completed `set` command.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::editor::{Command, Editor, LineRef, Page, Pick, Query, ThingRef, ValueDraft, ValueForm};
use desen_core::syntax::{format_package, parse_package, parse_value};
use desen_core::value::Value;

fn editor() -> Editor {
    let files = [
        (
            "package.dsn".to_string(),
            b"desen 1\n\npackage acme/value-builder\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n  state.local: { $shown = true, $optional: boolean? }\n\n  thing target\n    state.local: { $own = true }\n    structure.each: [true, false]\n\n  thing other\n    state.local: { $alien = false }\n\n  thing repeated\n    structure.each: [true, false] as $flag\n\n    thing nested\n      structure.each: [true, false] as $inner\n\n  thing configured\n    structure.instance: configurable\n".to_vec(),
        ),
        (
            "templates/configurable.dsn".to_string(),
            b"thing configurable\n  structure.template: true\n  structure.parameters: { $settings: { finish: number?, count: number? } = {}, $label: text = \"hello\" }\n".to_vec(),
        ),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:#?}", editor.errors());
    editor.apply(&Command::Select(Some(target()))).unwrap()
}

fn target() -> ThingRef {
    ThingRef { page: Page::new("home"), path: vec!["home".into(), "target".into()] }
}

fn root() -> ThingRef {
    ThingRef { page: Page::new("home"), path: vec!["home".into()] }
}

struct DraftSession {
    editor: Editor,
    before: Vec<(String, String)>,
}

impl DraftSession {
    fn new() -> Self {
        let editor = editor();
        let before = format_package(editor.document());
        DraftSession { editor, before }
    }

    fn unchanged(&self) {
        assert_eq!(format_package(self.editor.document()), self.before);
    }

    fn begin(&self, thing: &ThingRef, key: &str) -> ValueDraft {
        let draft = self.editor.begin_value(&LineRef::new(thing, key)).unwrap();
        assert!(!draft.is_complete());
        self.unchanged();
        draft
    }

    fn labels(&self, draft: &ValueDraft) -> Vec<String> {
        let labels = self
            .editor
            .options(&Query::ValuePart(draft.clone()))
            .into_iter()
            .map(|choice| choice.label)
            .collect();
        self.unchanged();
        labels
    }

    fn pick(&self, draft: &ValueDraft, label: &str) -> Pick {
        let choices = self.editor.options(&Query::ValuePart(draft.clone()));
        let choice = choices.iter().find(|choice| choice.label == label).unwrap_or_else(|| {
            panic!("`{label}` missing; offered: {:?}", choices.iter().map(|c| &c.label).collect::<Vec<_>>())
        });
        self.unchanged();
        choice.pick.clone()
    }

    fn choose(&self, draft: &ValueDraft, label: &str) -> ValueDraft {
        let pick = self.pick(draft, label);
        let next = self.editor.choose_value(draft, &pick).unwrap();
        self.unchanged();
        next
    }

    fn input(&self, draft: &ValueDraft, label: &str, text: &str) -> ValueDraft {
        let Pick::Input(input) = self.pick(draft, label) else { panic!("`{label}` is not an input") };
        let next = self.editor.complete_value_input(draft, &input, text).unwrap();
        self.unchanged();
        next
    }

    fn finish(&self, draft: &ValueDraft, expected: &str) -> Editor {
        assert!(draft.is_complete(), "{draft:?}");
        assert!(self.labels(draft).is_empty());
        let command = self.editor.finish_value(draft).unwrap();
        let value = parse_value(&draft.line().key, expected).unwrap();
        assert_eq!(command, Command::Set(draft.line().clone(), value));
        self.unchanged();
        let after = self.editor.apply(&command).unwrap();
        assert_ne!(format_package(after.document()), self.before);
        assert!(after.errors().is_empty(), "{:#?}", after.errors());
        after
    }
}

#[test]
fn point_fields_are_required_and_committed_together() {
    let session = DraftSession::new();
    let draft = session.begin(&target(), "scroll.offset");
    let draft = session.choose(&draft, "<record>");
    assert!(session.labels(&draft).contains(&"x".to_string()));
    assert!(session.labels(&draft).contains(&"y".to_string()));
    assert!(!session.labels(&draft).contains(&"finish".to_string()));
    assert!(session.editor.choose_value(&draft, &Pick::Finish).is_err());
    assert!(session.editor.finish_value(&draft).is_err());
    let draft = session.choose(&draft, "x");
    let draft = session.input(&draft, "<number>", "12");
    assert!(!session.labels(&draft).contains(&"finish".to_string()));
    let draft = session.choose(&draft, "y");
    let draft = session.input(&draft, "<number>", "-4");
    let draft = session.choose(&draft, "finish");
    let after = session.finish(&draft, "{ x: 12, y: -4 }");
    let source =
        &format_package(after.document()).into_iter().find(|(path, _)| path == "pages/home.dsn").unwrap().1;
    assert_eq!(source.matches("scroll.offset:").count(), 1);
    assert!(!source.contains("scroll.offset.x:"));
}

#[test]
fn boolean_literal_conditions_can_be_nested_and_completed() {
    let session = DraftSession::new();
    let draft = session.begin(&target(), "existence.visible");
    let draft = session.choose(&draft, "<conditional>");
    let draft = session.choose(&draft, "<conditional>");
    let draft = session.choose(&draft, "true");
    let draft = session.choose(&draft, "false");
    let draft = session.choose(&draft, "true");
    let draft = session.choose(&draft, "false");
    let draft = session.choose(&draft, "true");
    session.finish(&draft, "(true ? false : true) ? false : true");
}

#[test]
fn shadow_list_keeps_unselected_optional_fields_absent() {
    let session = DraftSession::new();
    let draft = session.begin(&target(), "appearance.effect.shadow");
    let draft = session.choose(&draft, "<list>");
    let draft = session.choose(&draft, "add item");
    let draft = session.choose(&draft, "<record>");
    assert!(!session.labels(&draft).contains(&"finish".to_string()));
    let draft = session.choose(&draft, "color");
    let draft = session.input(&draft, "<color>", "#102030");
    let draft = session.choose(&draft, "finish");
    let draft = session.choose(&draft, "finish");
    session.finish(&draft, "[{ color: #102030 }]");
    let Value::List(items) = draft.value() else { panic!() };
    let Value::Record(shadow) = &items[0] else { panic!() };
    assert_eq!(shadow.len(), 1);
    for field in ["x", "y", "blur", "spread", "inset"] {
        assert!(shadow.get(field).is_none(), "`{field}` must stay absent");
    }
}

#[test]
fn a_conditional_reads_boolean_state_from_an_ancestor() {
    let session = DraftSession::new();
    let draft = session.begin(&target(), "existence.visible");
    let draft = session.choose(&draft, "<conditional>");
    assert!(!session.labels(&draft).contains(&"$optional".to_string()));
    let draft = session.choose(&draft, "$shown");
    let draft = session.choose(&draft, "true");
    assert!(!draft.is_complete());
    let draft = session.choose(&draft, "false");
    session.finish(&draft, "$shown ? true : false");
}

#[test]
fn none_is_offered_only_inside_an_optional_value_slot() {
    let session = DraftSession::new();
    let root_draft = session.begin(&target(), "appearance.effect.shadow");
    assert!(!session.labels(&root_draft).contains(&"none".to_string()));
    assert!(session.editor.choose_value(&root_draft, &Pick::Value(Value::None)).is_err());
    let draft = session.choose(&root_draft, "<list>");
    let draft = session.choose(&draft, "add item");
    let draft = session.choose(&draft, "<record>");
    let draft = session.choose(&draft, "color");
    assert!(!session.labels(&draft).contains(&"none".to_string()));
    assert!(session.editor.choose_value(&draft, &Pick::Value(Value::None)).is_err());
    let draft = session.input(&draft, "<color>", "#102030");
    let draft = session.choose(&draft, "x");
    let draft = session.choose(&draft, "none");
    let draft = session.choose(&draft, "finish");
    let draft = session.choose(&draft, "finish");
    session.finish(&draft, "[{ color: #102030, x: none }]");
    let draft = session.begin(&target(), "geometry.size.width");
    assert!(!session.labels(&draft).contains(&"none".to_string()));
    let draft = session.choose(&draft, "<conditional>");
    let draft = session.choose(&draft, "$shown");
    let draft = session.input(&draft, "<length>", "0");
    let draft = session.choose(&draft, "none");
    session.finish(&draft, "$shown ? 0 : none");
}

#[test]
fn static_screen_roles_offer_no_dynamic_form() {
    let session = DraftSession::new();
    let draft = session.begin(&root(), "structure.screen");
    assert!(!session.labels(&draft).contains(&"<conditional>".to_string()));
    assert!(!session.labels(&draft).contains(&"$shown".to_string()));
    assert!(session.editor.choose_value(&draft, &Pick::Form(ValueForm::Conditional)).is_err());
    let draft = session.choose(&draft, "true");
    session.finish(&draft, "true");
}

#[test]
fn literal_inputs_and_picks_must_belong_to_the_current_slot() {
    let session = DraftSession::new();
    let draft = session.begin(&target(), "scroll.offset");
    assert!(session.editor.choose_value(&draft, &Pick::Form(ValueForm::List)).is_err());
    assert!(session.editor.choose_value(&draft, &Pick::Field("x".into())).is_err());
    let draft = session.choose(&draft, "<record>");
    assert!(session.editor.choose_value(&draft, &Pick::Field("unknown".into())).is_err());
    let draft = session.choose(&draft, "x");
    assert!(session.editor.choose_value(&draft, &Pick::Value(Value::Boolean(true))).is_err());
    let Pick::Input(input) = session.pick(&draft, "<number>") else { panic!() };
    for text in ["#FFFFFF", "1 + 2", "not-a-number"] {
        assert!(session.editor.complete_value_input(&draft, &input, text).is_err(), "{text}");
    }
    let mut unrelated = input.clone();
    unrelated.key = "content.text.size".into();
    assert!(session.editor.complete_value_input(&draft, &unrelated, "1").is_err());
    session.unchanged();
    let draft = session.input(&draft, "<number>", "0");
    let draft = session.choose(&draft, "y");
    let draft = session.input(&draft, "<number>", "2");
    let draft = session.choose(&draft, "finish");
    session.finish(&draft, "{ x: 0, y: 2 }");
}

#[test]
fn changed_documents_reject_stale_drafts() {
    let session = DraftSession::new();
    let draft = session.begin(&target(), "existence.visible");
    let changed = session
        .editor
        .apply(&Command::Set(LineRef::new(&target(), "geometry.size.width"), Value::Number(42.0)))
        .unwrap();
    assert!(changed.options(&Query::ValuePart(draft.clone())).is_empty());
    assert!(changed.choose_value(&draft, &Pick::Value(Value::Boolean(true))).is_err());
    let complete = session.choose(&draft, "true");
    assert!(changed.finish_value(&complete).is_err());
    assert!(session.editor.finish_value(&complete).is_ok());
    let point = session.begin(&target(), "scroll.offset");
    let point = session.choose(&point, "<record>");
    let point = session.choose(&point, "x");
    let Pick::Input(input) = session.pick(&point, "<number>") else { panic!() };
    assert!(changed.complete_value_input(&point, &input, "0").is_err());
    session.unchanged();
}

#[test]
fn changing_selection_preserves_the_drafts_original_target_and_scope() {
    let session = DraftSession::new();
    let draft = session.begin(&target(), "existence.visible");
    let draft = session.choose(&draft, "<conditional>");
    let other = ThingRef { page: Page::new("home"), path: vec!["home".into(), "other".into()] };
    let changed = session.editor.apply(&Command::Select(Some(other))).unwrap();
    assert_eq!(format_package(changed.document()), session.before);
    let options = changed.options(&Query::ValuePart(draft.clone()));
    assert!(options.iter().any(|choice| choice.label == "$shown"));
    assert!(!options.iter().any(|choice| choice.label == "$alien"));
    let condition = session.pick(&draft, "$shown");
    let draft = changed.choose_value(&draft, &condition).unwrap();
    let draft = changed.choose_value(&draft, &Pick::Value(Value::Boolean(false))).unwrap();
    let draft = changed.choose_value(&draft, &Pick::Value(Value::Boolean(true))).unwrap();
    let command = changed.finish_value(&draft).unwrap();
    assert_eq!(
        command,
        Command::Set(
            LineRef::new(&target(), "existence.visible"),
            parse_value("existence.visible", "$shown ? false : true").unwrap()
        )
    );
    assert_eq!(format_package(changed.document()), session.before);
    assert!(changed.apply(&command).is_ok());
}

#[test]
fn false_is_a_complete_authored_value() {
    let session = DraftSession::new();
    let draft = session.begin(&target(), "existence.visible");
    let draft = session.choose(&draft, "false");
    assert_eq!(draft.value(), Value::Boolean(false));
    session.finish(&draft, "false");
}

#[test]
fn implicit_each_items_are_offered_as_boolean_conditions() {
    let session = DraftSession::new();
    let draft = session.begin(&target(), "existence.visible");
    let draft = session.choose(&draft, "<conditional>");
    let draft = session.choose(&draft, "$item");
    let draft = session.choose(&draft, "true");
    let draft = session.choose(&draft, "false");
    session.finish(&draft, "$item ? true : false");
}

#[test]
fn mount_conditions_offer_only_values_available_before_mount() {
    let session = DraftSession::new();
    let draft = session.begin(&target(), "existence.mounted");
    let draft = session.choose(&draft, "<conditional>");
    let labels = session.labels(&draft);
    for name in ["$shown", "$item"] {
        assert!(labels.iter().any(|label| label == name), "{labels:?}");
    }
    for name in ["$own", "$optional", "$alien"] {
        assert!(!labels.iter().any(|label| label == name), "{labels:?}");
    }
    let draft = session.choose(&draft, "$item");
    let draft = session.choose(&draft, "true");
    let draft = session.choose(&draft, "false");
    session.finish(&draft, "$item ? true : false");
}

#[test]
fn a_field_named_finish_remains_distinct_from_closing_its_record() {
    let session = DraftSession::new();
    let configured = ThingRef { page: Page::new("home"), path: vec!["home".into(), "configured".into()] };
    let draft = session.begin(&configured, "settings");
    let draft = session.choose(&draft, "<record>");
    let choices = session.editor.options(&Query::ValuePart(draft.clone()));
    let labels: std::collections::BTreeSet<_> = choices.iter().map(|choice| &choice.label).collect();
    assert_eq!(labels.len(), choices.len(), "every option label must be unique: {choices:?}");
    assert!(choices.iter().any(|choice| choice.pick == Pick::Finish));
    let field = choices.iter().find(|choice| choice.pick == Pick::Field("finish".into())).unwrap();
    let draft = session.choose(&draft, &field.label);
    let draft = session.input(&draft, "<number>", "0");
    let choices = session.editor.options(&Query::ValuePart(draft.clone()));
    let close = choices.iter().find(|choice| choice.pick == Pick::Finish).unwrap();
    let draft = session.choose(&draft, &close.label);
    session.finish(&draft, "{ finish: 0 }");
}

#[test]
fn an_existing_missing_field_error_does_not_make_an_incomplete_draft_finishable() {
    let files = [
        (
            "package.dsn".to_string(),
            b"desen 1\n\npackage acme/value-builder\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n\n  thing target\n    scroll.offset: { x: 1 }\n".to_vec(),
        ),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().iter().any(|diagnostic| diagnostic.code == "D2407"));
    let before = format_package(editor.document());
    let session = DraftSession { editor, before };
    let draft = session.begin(&target(), "scroll.offset");
    let draft = session.choose(&draft, "<record>");
    assert!(!session.labels(&draft).contains(&"finish".into()));
    assert!(session.editor.choose_value(&draft, &Pick::Finish).is_err());
    let draft = session.choose(&draft, "x");
    let draft = session.input(&draft, "<number>", "0");
    assert!(!session.labels(&draft).contains(&"finish".into()));
    assert!(session.editor.choose_value(&draft, &Pick::Finish).is_err());
    let draft = session.choose(&draft, "y");
    let draft = session.input(&draft, "<number>", "0");
    let draft = session.choose(&draft, "finish");
    session.finish(&draft, "{ x: 0, y: 0 }");
}

#[test]
fn conditional_arguments_can_leave_a_defaulted_parameter_unassigned() {
    let session = DraftSession::new();
    let configured = ThingRef { page: Page::new("home"), path: vec!["home".into(), "configured".into()] };
    let draft = session.begin(&configured, "label");
    assert!(!session.labels(&draft).iter().any(|label| label == "none"));
    let draft = session.choose(&draft, "<conditional>");
    let draft = session.choose(&draft, "$shown");
    let draft = session.input(&draft, "<text>", "Selected");
    let draft = session.choose(&draft, "none");
    session.finish(&draft, "$shown ? \"Selected\" : none");
}

#[test]
fn preexisting_bind_argument_errors_do_not_offer_wrong_lvalues_or_own_state() {
    let files = [
        (
            "package.dsn".to_string(),
            b"desen 1\n\npackage acme/value-builder\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n  state.local: { $plain = true, $exact: boolean? }\n\n  thing wrong-bind\n    value: $plain\n    structure.instance: bound\n\n  thing own-bind\n    value: $local\n    state.local: { $local: boolean? }\n    structure.instance: bound\n".to_vec(),
        ),
        (
            "templates/bound.dsn".to_string(),
            b"thing bound\n  structure.template: true\n  structure.parameters: { $value: bind boolean? }\n".to_vec(),
        ),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let editor = Editor::new(&package.unwrap());
    for code in ["D3002", "D3004"] {
        assert!(editor.errors().iter().any(|diagnostic| diagnostic.code == code), "{:#?}", editor.errors());
    }
    let before = format_package(editor.document());
    let session = DraftSession { editor, before };
    for (name, rejected) in [("wrong-bind", "$plain"), ("own-bind", "$local")] {
        let thing = ThingRef { page: Page::new("home"), path: vec!["home".into(), name.into()] };
        let draft = session.begin(&thing, "value");
        let labels = session.labels(&draft);
        assert!(labels.iter().any(|label| label == "$exact"), "{labels:?}");
        assert!(!labels.iter().any(|label| label == rejected), "{labels:?}");
        assert!(!labels.iter().any(|label| label == "<conditional>"), "{labels:?}");
        let rejected = parse_value("value", rejected).unwrap();
        assert!(session.editor.choose_value(&draft, &Pick::Value(rejected)).is_err());
        let draft = session.choose(&draft, "$exact");
        assert!(draft.is_complete());
        let command = session.editor.finish_value(&draft).unwrap();
        assert_eq!(command, Command::Set(draft.line().clone(), parse_value("value", "$exact").unwrap()));
        session.unchanged();
        let after = session.editor.apply(&command).unwrap();
        let identity = draft.line().identity();
        assert!(
            after.errors().iter().all(|diagnostic| diagnostic.identity.as_deref() != Some(identity.as_str()))
        );
    }
}

#[test]
fn explicit_each_aliases_are_available_in_their_own_and_descendant_scope() {
    let session = DraftSession::new();
    let nested =
        ThingRef { page: Page::new("home"), path: vec!["home".into(), "repeated".into(), "nested".into()] };
    let draft = session.begin(&nested, "existence.visible");
    let draft = session.choose(&draft, "<conditional>");
    let labels = session.labels(&draft);
    for name in ["$shown", "$flag", "$inner"] {
        assert!(labels.iter().any(|label| label == name), "{labels:?}");
    }
    assert!(!labels.iter().any(|label| label == "$item"), "{labels:?}");
    let draft = session.choose(&draft, "$flag");
    let draft = session.choose(&draft, "true");
    let draft = session.choose(&draft, "false");
    session.finish(&draft, "$flag ? true : false");
}

#[test]
fn missing_line_targets_cannot_start_a_value_draft() {
    let session = DraftSession::new();
    assert!(session.editor.begin_value(&LineRef::new(&target().child("missing"), "scroll.offset")).is_err());
    assert!(session.editor.begin_value(&LineRef::new(&target(), "scroll.offset.x")).is_err());
    session.unchanged();
}
