//! Existing Engine message/state APIs: schema03 validation and masked editing.
use super::*;

const ROOT: &str = "screens/app.dsn#app";
fn app(rows: &str) -> Engine {
    running_app(&format!(
        r#"thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: {{ $value = "", $error: text?, $required = false, $show = true }}
  state.derived: {{ $valid = @field.input.validation.valid, $touched = @field.input.validation.touched }}
  interaction.keyboard.key("F2"): set $show = false
  interaction.keyboard.key("F3"): set $show = true
  interaction.keyboard.key("F4"): set $value = "external"
  interaction.keyboard.key("F5"): set $error = "Rejected"
  interaction.keyboard.key("F6"): set $error = none
  interaction.keyboard.key("F7"): set $required = true
  interaction.keyboard.key("F8"): set $value = ""

  thing field
    geometry.size.width: 240
    geometry.size.height: 30
    existence.mounted: $show
    input.type: line
    input.value: $value
    input.required: $required
    input.validation.error: $error
{rows}

  thing next
    geometry.size.width: 240
    geometry.size.height: 30
    input.type: line
"#
    ))
}
fn value(e: &mut Engine, name: &str) -> Value {
    e.state(ROOT, name).unwrap()
}
fn send_key(e: &mut Engine, t: f64, id: u64, key_name: &str) {
    e.send(key(t, id, key_name, false));
    tick(e, t + 0.1);
}
fn focus(e: &mut Engine) {
    send_key(e, 3.0, 1, "Tab");
    assert_eq!(e.focused(), e.find("screens/app.dsn#app/field"));
}
fn insert(e: &mut Engine, t: f64, id: u64, s: &str) {
    e.send(text_event(t, id, TextEvent::Insert { text: s.to_owned() }));
    tick(e, t + 0.1);
}

#[test]
fn validation_required_error_and_value_are_real_reactive_inputs() {
    let mut e = app("");
    assert_eq!(value(&mut e, "valid"), Value::Boolean(true));
    send_key(&mut e, 3.0, 1, "F7");
    assert_eq!(value(&mut e, "valid"), Value::Boolean(false), "required empty is invalid without focus");
    send_key(&mut e, 4.0, 2, "F4");
    assert_eq!(value(&mut e, "valid"), Value::Boolean(true));
    send_key(&mut e, 5.0, 3, "F5");
    assert_eq!(value(&mut e, "valid"), Value::Boolean(false));
    send_key(&mut e, 6.0, 4, "F6");
    assert_eq!(value(&mut e, "valid"), Value::Boolean(true));
    assert_eq!(value(&mut e, "touched"), Value::Boolean(false), "design writes do not touch");
}

#[test]
fn an_incomplete_mask_is_invalid_before_any_user_edit() {
    let mut e = app("    input.formatting.mask: \"##-##\"");
    assert_eq!(value(&mut e, "valid"), Value::Boolean(false));
    assert_eq!(value(&mut e, "touched"), Value::Boolean(false));
    focus(&mut e);
    insert(&mut e, 4.0, 2, "1234");
    assert_eq!(value(&mut e, "value"), text("12-34"));
    assert_eq!(value(&mut e, "valid"), Value::Boolean(true));
}

#[test]
fn touched_tracks_real_edits_and_survives_reset_until_remount() {
    let mut e = app("");
    focus(&mut e);
    insert(&mut e, 4.0, 2, "x");
    assert_eq!(value(&mut e, "touched"), Value::Boolean(true));
    send_key(&mut e, 5.0, 3, "F8");
    assert_eq!(value(&mut e, "value"), text(""));
    assert_eq!(value(&mut e, "touched"), Value::Boolean(true));
    send_key(&mut e, 6.0, 4, "F2");
    assert!(e.find("screens/app.dsn#app/field").is_none());
    send_key(&mut e, 7.0, 5, "F3");
    assert!(e.find("screens/app.dsn#app/field").is_some());
    assert_eq!(value(&mut e, "touched"), Value::Boolean(false));
}

#[test]
fn committing_an_unchanged_editing_session_touches_the_input() {
    let mut e = app("");
    focus(&mut e);
    assert_eq!(value(&mut e, "touched"), Value::Boolean(false));
    send_key(&mut e, 4.0, 2, "Enter");
    assert_eq!(value(&mut e, "touched"), Value::Boolean(true));
}

#[test]
fn leaving_an_unchanged_editing_session_touches_the_input() {
    let mut e = app("");
    focus(&mut e);
    send_key(&mut e, 4.0, 2, "Tab");
    assert_eq!(value(&mut e, "touched"), Value::Boolean(true));
}

#[test]
fn mask_slots_use_unicode_categories_graphemes_and_literal_escapes() {
    let mut e = app(r##"    input.formatting.mask: "#A*\\#"
    input.formatting.case: upper"##);
    focus(&mut e);
    insert(&mut e, 4.0, 2, "٣é👩‍💻");
    assert_eq!(value(&mut e, "value"), text("٣É👩‍💻#"));
    assert_eq!(value(&mut e, "valid"), Value::Boolean(true));
    insert(&mut e, 5.0, 3, "extra");
    assert_eq!(value(&mut e, "value"), text("٣É👩‍💻#"));
}

#[test]
fn masked_replace_composition_and_literal_deletion_share_the_edit_pipeline() {
    let mut e = app("    input.formatting.mask: \"##-##\"");
    focus(&mut e);
    e.send(text_event(4.0, 2, TextEvent::Compose { text: "1234".into(), cursor: 4 }));
    tick(&mut e, 4.1);
    assert_eq!(value(&mut e, "value"), text(""), "preedit does not write the source");
    e.send(text_event(5.0, 3, TextEvent::ComposeEnd { text: "1234".into() }));
    tick(&mut e, 5.1);
    assert_eq!(value(&mut e, "value"), text("12-34"));
    e.send(text_event(
        6.0,
        4,
        TextEvent::Replace { range: TextRange { start: 0, end: 5 }, text: "56".into() },
    ));
    tick(&mut e, 6.1);
    assert_eq!(value(&mut e, "value"), text("56-"));
    send_key(&mut e, 7.0, 5, "Backspace");
    assert_eq!(value(&mut e, "value"), text("5"), "backspace crosses the inserted literal");
    assert_eq!(value(&mut e, "valid"), Value::Boolean(false));
}

#[test]
fn mask_does_not_format_external_writes_and_invalid_typing_does_not_touch() {
    let mut e = app("    input.formatting.mask: \"##\"");
    focus(&mut e);
    insert(&mut e, 4.0, 2, "letters");
    assert_eq!(value(&mut e, "value"), text(""));
    assert_eq!(value(&mut e, "touched"), Value::Boolean(false));
    send_key(&mut e, 5.0, 3, "F4");
    assert_eq!(value(&mut e, "value"), text("external"), "source writes bypass formatting");
    assert_eq!(value(&mut e, "valid"), Value::Boolean(false));
}

#[test]
fn mask_precedes_max_length_and_multiline_and_one_way_inputs_keep_their_contracts() {
    let mut line = app("    input.formatting.mask: \"##-##\"\n    input.formatting.max-length: 4");
    focus(&mut line);
    insert(&mut line, 4.0, 2, "1234");
    assert_eq!(value(&mut line, "value"), text("12-3"), "the mask's literal counts toward max-length");
    assert_eq!(value(&mut line, "valid"), Value::Boolean(false), "a max-length truncated mask is incomplete");
    let mut multi = running_app(
        "thing app\n  state.local: { $value = \"\" }\n  state.derived: { $valid = @field.input.validation.valid }\n\n  thing field\n    geometry.size.width: 240\n    geometry.size.height: 80\n    input.type: multiline\n    input.value: $value\n    input.formatting.mask: \"##\"\n",
    );
    focus(&mut multi);
    insert(&mut multi, 4.0, 2, "ab\nc");
    assert_eq!(value(&mut multi, "value"), text("ab\nc"), "a multiline input ignores the mask");
    assert_eq!(value(&mut multi, "valid"), Value::Boolean(true));
    let mut locked = running_app(
        "thing app\n  state.derived: { $touched = @field.input.validation.touched }\n\n  thing field\n    geometry.size.width: 240\n    input.type: line\n    input.value: \"locked\"\n",
    );
    focus(&mut locked);
    insert(&mut locked, 4.0, 2, "x");
    assert_eq!(
        value(&mut locked, "touched"),
        Value::Boolean(false),
        "one-way input discards the attempted value change"
    );
}
