//! Font options use the package's real resource inventory through the language bridge.

use super::*;
use crate::value::FileRef;

fn eval(vars: &[(&str, Value)], source: &str) -> Value {
    let mut env = FakeEnv::new();
    for (name, value) in vars {
        env.vars.insert(name.to_string(), value.clone());
    }
    run_in(&mut env, source).unwrap_or_else(|e| panic!("{source}: {e:?}"))
}

fn field(value: &Value, name: &str) -> Value {
    let Value::Record(record) = value else { panic!("not a record: {value:?}") };
    record.get(name).unwrap_or_else(|| panic!("no {name}: {value:?}")).clone()
}

fn document() -> Value {
    let font =
        Value::File(FileRef::new("400.ttf", "font/ttf", crate::text::bundled::SANS_UPRIGHT_BYTES.to_vec()));
    let files = record(&[
        (
            "package.dsn",
            text(
                "desen 1\n\npackage test/fonts\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  uses\n    ui: \"test/library@1.0.0\"\n",
            ),
        ),
        (
            "pages/home.dsn",
            text("page home\n\nthing home\n\n  thing target\n    structure.instance: styled\n"),
        ),
        (
            "templates/styled.dsn",
            text(
                "thing styled\n  structure.template: true\n  structure.parameters: { $style: Style?, $face: Face? }\n",
            ),
        ),
        ("types.dsn", text("type Face = font\n\ntype Style = { family: Face, spare: Face? }\n")),
        ("variables/fonts.dsn", text("variables fonts: font\n  body: sans\n")),
        ("assets/fonts/brand/400.ttf", font.clone()),
        ("assets/fonts/brand/700.ttf", font.clone()),
        ("assets/vectors/icon.svg", text("<svg/>")),
        (
            "packages/ui/package.dsn",
            text("desen 1\n\npackage test/library\n  version: \"1.0.0\"\n  engine: \"1.0\"\n"),
        ),
        ("packages/ui/assets/fonts/display/400.ttf", font.clone()),
        (
            "packages/ui/packages/inner/package.dsn",
            text("desen 1\n\npackage test/inner\n  version: \"1.0.0\"\n  engine: \"1.0\"\n"),
        ),
        ("packages/ui/packages/inner/assets/fonts/hidden/400.ttf", font.clone()),
        (
            "packages/unused/package.dsn",
            text("desen 1\n\npackage test/unused\n  version: \"1.0.0\"\n  engine: \"1.0\"\n"),
        ),
        ("packages/unused/assets/fonts/stray/400.ttf", font),
    ]);
    let parsed = eval(&[("files", files)], "parse-package($files)");
    assert_eq!(field(&parsed, "diagnostics"), list(vec![]), "{parsed:?}");
    field(&parsed, "document")
}

fn target(key: &str) -> String {
    format!("pages/home.dsn#home/target@{key}")
}

fn begin(document: &Value, key: &str) -> Value {
    let result =
        eval(&[("doc", document.clone()), ("target", text(&target(key)))], "begin-value($doc, $target)");
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    field(&result, "draft")
}

fn labels(result: Value) -> Vec<String> {
    assert_eq!(field(&result, "refusal"), Value::None, "{result:?}");
    let Value::List(choices) = field(&result, "choices") else { panic!() };
    choices
        .iter()
        .map(|c| match field(c, "label") {
            Value::Text(t) => t.to_string(),
            _ => panic!(),
        })
        .collect()
}

fn choose(document: &Value, draft: &Value, label: &str) -> Value {
    let result = eval(
        &[("doc", document.clone()), ("draft", draft.clone()), ("label", text(label))],
        "choose-value($doc, $draft, first(filter(value-options($doc, $draft).choices, $c -> $c.label == $label)))",
    );
    assert_eq!(field(&result, "refusal"), Value::None, "{label}: {result:?}");
    field(&result, "draft")
}

fn font_labels(document: &Value, key: &str) -> Vec<String> {
    labels(eval(
        &[("doc", document.clone()), ("target", text(&target(key)))],
        "editor-options($doc, { kind: set-value, target: $target })",
    ))
}

#[test]
fn font_facets_offer_engine_families_without_authoring_one() {
    let doc = document();
    let before = eval(&[("doc", doc.clone())], "format-package($doc).files");
    let choices = font_labels(&doc, "content.text.font");
    for name in ["sans", "mono", "emoji"] {
        assert!(choices.iter().any(|c| c == name), "{choices:?}");
    }
    assert_eq!(eval(&[("doc", doc.clone())], "format-package($doc).files"), before);
    let options = labels(eval(
        &[("doc", doc), ("selection", text("pages/home.dsn#home/target"))],
        "editor-options($doc, { kind: set-target, level: { kind: property-path, path: \"content.text\" } }, $selection)",
    ));
    assert!(options.iter().any(|c| c == "content.text.font"), "{options:?}");
}

#[test]
fn font_choices_keep_local_and_direct_dependency_inventory_through_commands() {
    let doc = document();
    let choices = font_labels(&doc, "content.text.font");
    assert_eq!(choices.iter().filter(|c| *c == "brand").count(), 1, "{choices:?}");
    assert!(choices.iter().any(|c| c == "ui::display"), "{choices:?}");
    assert!(
        !choices.iter().any(|c| c.contains("icon") || c.contains("hidden") || c.contains("stray")),
        "{choices:?}"
    );
    let draft = choose(&doc, &begin(&doc, "content.text.font"), "ui::display");
    let changed = eval(
        &[("doc", doc.clone()), ("draft", draft)],
        "run-command($doc, finish-value($doc, $draft).command).document",
    );
    assert_ne!(changed, Value::None);
    assert_eq!(field(&changed, "fonts"), field(&doc, "fonts"));
    assert_eq!(field(&changed, "dependencies"), field(&doc, "dependencies"));
    assert!(font_labels(&changed, "content.text.font").iter().any(|c| c == "brand"));
}

#[test]
fn font_parameter_and_nested_record_holes_share_the_font_inventory() {
    let doc = document();
    let choices = font_labels(&doc, "face");
    for name in ["var(fonts.body)", "sans", "brand", "ui::display"] {
        assert!(choices.iter().any(|c| c == name), "{choices:?}");
    }
    let draft = begin(&doc, "style");
    let draft = choose(&doc, &draft, "<record>");
    let draft = choose(&doc, &draft, "family");
    let choices =
        labels(eval(&[("doc", doc.clone()), ("draft", draft.clone())], "value-options($doc, $draft)"));
    for name in ["var(fonts.body)", "mono", "brand", "ui::display"] {
        assert!(choices.iter().any(|c| c == name), "{choices:?}");
    }
    let draft = choose(&doc, &draft, "brand");
    let draft = choose(&doc, &draft, "finish");
    let finished = eval(&[("doc", doc), ("draft", draft)], "finish-value($doc, $draft)");
    assert_eq!(field(&finished, "refusal"), Value::None, "{finished:?}");
}

#[test]
fn changing_resources_rejects_a_draft_even_when_dsn_source_is_unchanged() {
    let doc = document();
    let draft = begin(&doc, "content.text.value");
    let Value::Record(fields) = &doc else { panic!() };
    let changed = Value::record(
        fields
            .iter()
            .map(|(key, value)| (key.clone(), if &**key == "fonts" { list(vec![]) } else { value.clone() }))
            .collect(),
    );
    let result = eval(&[("doc", changed), ("draft", draft)], "value-options($doc, $draft)");
    assert_ne!(
        field(&result, "refusal"),
        Value::None,
        "resource changes must invalidate the baseline: {result:?}"
    );
}
