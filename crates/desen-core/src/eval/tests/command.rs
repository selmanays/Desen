//! `run-command` (spec 05 §15.9, 08 §8.1 item 1, §8.3–§8.4): one editor
//! command applied to a document value through the language, as a design
//! that is an editor runs it.

use super::*;

const MANIFEST: &str =
    "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

/// `home` is free and holds a free `frame`, which holds a `label`.
const HOME: &str = "thing home\n  layout.flow: free\n\n  thing frame\n    layout.flow: free\n\n    thing label\n      content.text.value: \"Hi\"\n";

const CHIP: &str = "thing chip\n  structure.template: true\n";

/// Evaluates `source` with `$name` bound to each value.
fn eval(vars: &[(&str, Value)], source: &str) -> EvalResult<Value> {
    let mut env = FakeEnv::new();
    for (name, value) in vars {
        env.vars.insert(name.to_string(), value.clone());
    }
    run_in(&mut env, source)
}

fn field(value: &Value, name: &str) -> Value {
    match value {
        Value::Record(record) => record.get(name).cloned().unwrap_or_else(|| panic!("no field `{name}`")),
        other => panic!("not a record: {other:?}"),
    }
}

/// The document of the test package: `home` and the `chip` template.
fn document() -> Value {
    let files = record(&[
        ("package.dsn", text(MANIFEST)),
        ("screens/home.dsn", text(HOME)),
        ("templates/chip.dsn", text(CHIP)),
    ]);
    let parsed = eval(&[("files", files)], "parse-package($files)").unwrap();
    assert_eq!(field(&parsed, "diagnostics"), list(vec![]));
    field(&parsed, "document")
}

/// `run-command($document, <command>)`, or with a selection.
fn run_command(document: &Value, command: &str, selection: Option<&str>) -> Value {
    let source = match selection {
        Some(selection) => format!("run-command($document, {command}, \"{selection}\")"),
        None => format!("run-command($document, {command})"),
    };
    eval(&[("document", document.clone())], &source).unwrap_or_else(|e| panic!("{source}: {e:?}"))
}

/// A command that must be accepted: its document and selection.
fn accepted(document: &Value, command: &str, selection: Option<&str>) -> (Value, Value) {
    let result = run_command(document, command, selection);
    assert_eq!(field(&result, "refusal"), Value::None, "{command}: {result:?}");
    assert_eq!(field(&result, "diagnostics"), list(vec![]));
    (field(&result, "document"), field(&result, "selection"))
}

/// A command that must be refused: its refusal and diagnostic codes. A
/// refused command gives back the document and the selection unchanged.
fn refused(document: &Value, command: &str, selection: Option<&str>) -> (String, Vec<String>) {
    let result = run_command(document, command, selection);
    assert_eq!(&field(&result, "document"), document, "a refused command changes nothing");
    assert_eq!(field(&result, "selection"), selection.map_or(Value::None, text));
    let Value::Text(refusal) = field(&result, "refusal") else {
        panic!("{command} was accepted: {result:?}")
    };
    let Value::List(diagnostics) = field(&result, "diagnostics") else { panic!("diagnostics") };
    let codes = diagnostics
        .iter()
        .map(|d| match field(d, "code") {
            Value::Text(code) => code.to_string(),
            other => panic!("a code: {other:?}"),
        })
        .collect();
    (refusal.to_string(), codes)
}

/// The document's canonical text of one file.
fn file(document: &Value, path: &str) -> String {
    let formatted = eval(&[("document", document.clone())], "format-package($document)").unwrap();
    match field(&field(&formatted, "files"), path) {
        Value::Text(text) => text.to_string(),
        other => panic!("{path}: {other:?}"),
    }
}

/// The document is canonical: it is what its own text parses to (08 §5.3
/// item 2).
fn assert_canonical(document: &Value) {
    let again =
        eval(&[("document", document.clone())], "parse-package(format-package($document).files).document");
    assert_eq!(again.as_ref(), Ok(document), "the document is in normal form");
}

const HOME_ROOT: &str = "screens/home.dsn#home";
const FRAME: &str = "screens/home.dsn#home/frame";

/// 08 §8.3 item 4: `area(page)` and `inside(T)` bear the thing as the last
/// child, `before(S)` and `after(S)` right beside S; `add` names it by
/// 08 §8.7 and selects it (08 §8.2 item 5).
#[test]
fn add_bears_a_thing_at_each_placement_and_selects_it() {
    let start = document();
    let (d, selection) =
        accepted(&start, "{ op: add, placement: { at: area, target: \"screens/home.dsn\" } }", None);
    assert_eq!(selection, text("screens/home.dsn#home/thing-1"));
    assert_eq!(file(&d, "screens/home.dsn"), format!("{HOME}\n  thing thing-1\n"));
    assert_canonical(&d);

    let (d, selection) =
        accepted(&d, &format!("{{ op: add, placement: {{ at: inside, target: \"{FRAME}\" }} }}"), None);
    assert_eq!(selection, text("screens/home.dsn#home/frame/thing-2"));
    let (d, selection) =
        accepted(&d, &format!("{{ op: add, placement: {{ at: before, target: \"{FRAME}/label\" }} }}"), None);
    assert_eq!(selection, text("screens/home.dsn#home/frame/thing-3"));
    let (d, selection) =
        accepted(&d, &format!("{{ op: add, placement: {{ at: after, target: \"{FRAME}\" }} }}"), None);
    assert_eq!(selection, text("screens/home.dsn#home/thing-4"));
    assert_eq!(
        file(&d, "screens/home.dsn"),
        "thing home\n  layout.flow: free\n\n  thing frame\n    layout.flow: free\n\n    thing thing-3\n\n    \
         thing label\n      content.text.value: \"Hi\"\n\n    thing thing-2\n\n  thing thing-4\n\n  thing thing-1\n"
    );
    assert_canonical(&d);
    // A template page takes things too, into its own file.
    let (d, selection) =
        accepted(&d, "{ op: add, placement: { at: area, target: \"templates/chip.dsn\" } }", None);
    assert_eq!(selection, text("templates/chip.dsn#chip/thing-1"));
    assert_canonical(&d);
}

/// 08 §8.3: `set` writes a line at its canonical place, making it when it
/// is missing, and `remove` takes it out; the selection stays.
#[test]
fn set_and_remove_write_lines_in_canonical_order() {
    let start = document();
    let target = |key: &str| format!("{FRAME}@{key}");
    let (d, selection) = accepted(
        &start,
        &format!("{{ op: set, target: \"{}\", value: #FF0000 }}", target("appearance.fill.color")),
        Some(FRAME),
    );
    assert_eq!(selection, text(FRAME), "set keeps the selection");
    let (d, _) = accepted(
        &d,
        &format!("{{ op: set, target: \"{}\", value: 120 }}", target("geometry.size.width")),
        None,
    );
    let (d, _) = accepted(
        &d,
        &format!("{{ op: set, target: \"{}\", value: 40 }}", target("geometry.position.x")),
        None,
    );
    assert_eq!(
        file(&d, "screens/home.dsn"),
        "thing home\n  layout.flow: free\n\n  thing frame\n    geometry.position.x: 40\n    geometry.size.width: 120\n    \
         layout.flow: free\n    appearance.fill.color: #FF0000\n\n    thing label\n      content.text.value: \"Hi\"\n"
    );
    assert_canonical(&d);
    // A value is written as given; an expression stays an expression.
    let (d, _) = accepted(
        &d,
        &format!(
            "{{ op: set, target: \"{FRAME}/label@geometry.size.width\", value: parse-value(\"geometry.size.width\", \"10 + 20\").value }}"
        ),
        None,
    );
    assert!(file(&d, "screens/home.dsn").contains("      geometry.size.width: 10 + 20\n"));
    let (d, _) =
        accepted(&d, &format!("{{ op: remove, target: \"{FRAME}/label@geometry.size.width\" }}"), None);
    let (d, selection) = accepted(
        &d,
        &format!("{{ op: remove, target: \"{}\" }}", target("geometry.size.width")),
        Some(FRAME),
    );
    assert_eq!(selection, text(FRAME));
    assert!(!file(&d, "screens/home.dsn").contains("geometry.size.width"));
    assert_canonical(&d);
    // Taking out the last lines leaves the document the text parsed to.
    let (d, _) =
        accepted(&d, &format!("{{ op: remove, target: \"{}\" }}", target("geometry.position.x")), None);
    let (d, _) =
        accepted(&d, &format!("{{ op: remove, target: \"{}\" }}", target("appearance.fill.color")), None);
    assert_eq!(d, start);
}

/// 08 §8.4 item 1: a command that would add an error in the nodes it
/// writes is refused with those diagnostics and changes nothing; so is one
/// that names a missing target.
#[test]
fn a_refused_command_changes_nothing_and_says_why() {
    let start = document();
    let (refusal, codes) = refused(
        &start,
        &format!("{{ op: set, target: \"{FRAME}@geometry.size.width\", value: \"wide\" }}"),
        Some(FRAME),
    );
    assert_eq!(refusal, "The command would add errors.");
    assert_eq!(codes, ["D2406"]);
    // A whole value of none is never written (08 §8.10 item 1).
    let (_, codes) =
        refused(&start, &format!("{{ op: set, target: \"{FRAME}@geometry.size.width\" }}"), None);
    assert_eq!(codes, ["D2112"]);
    let (refusal, codes) =
        refused(&start, &format!("{{ op: remove, target: \"{FRAME}@geometry.size.width\" }}"), None);
    assert_eq!(
        (refusal.as_str(), codes.len()),
        ("There is no line `screens/home.dsn#home/frame@geometry.size.width`.", 0)
    );
    let (refusal, _) = refused(
        &start,
        "{ op: add, placement: { at: inside, target: \"screens/home.dsn#home/nowhere\" } }",
        None,
    );
    assert_eq!(refusal, "There is no such thing.");
    let (refusal, _) = refused(
        &start,
        &format!("{{ op: add, placement: {{ at: before, target: \"{HOME_ROOT}\" }} }}"),
        None,
    );
    assert_eq!(refusal, "A root has no siblings.");
    // A line that only a template root carries (D3013).
    let (_, codes) = refused(
        &start,
        &format!("{{ op: set, target: \"{FRAME}@structure.template\", value: true }}"),
        Some(FRAME),
    );
    assert_eq!(codes, ["D3013"]);
    let (refusal, _) = refused(&start, "{ op: add }", None);
    assert_eq!(refusal, "`add` needs a placement.");
    let (refusal, _) = refused(&start, "{ op: set, value: 1 }", None);
    assert_eq!(refusal, "`set` needs a target.");
}

/// A command, or a kind of target, that this engine build does not
/// implement is refused and says so; it is never ignored. Read-only nodes
/// are refused as such (08 §8.3 item 3).
#[test]
fn what_this_build_does_not_implement_is_refused_not_ignored() {
    let start = document();
    for op in ["duplicate", "add-asset", "fix", "undo", "redo"] {
        let command = format!("{{ op: {op}, target: \"{FRAME}\" }}");
        let (refusal, _) = refused(&start, &command, None);
        assert_eq!(refusal, format!("The command `{op}` is not implemented by this engine build."));
    }
    let (refusal, _) = refused(&start, "{ op: create, kind: type, name: \"Size\" }", None);
    assert_eq!(refusal, "`create` of a `type` is not implemented by this engine build.");
    let entry = format!("{HOME_ROOT}@state.local:$open");
    let (refusal, _) = refused(&start, &format!("{{ op: set, target: \"{entry}\", value: false }}"), None);
    assert_eq!(refusal, format!("`set` on `{entry}` is not implemented by this engine build."));
    let (refusal, _) = refused(&start, "{ op: delete, target: \"types.dsn#type:Size\" }", None);
    assert_eq!(refusal, "`delete` on `types.dsn#type:Size` is not implemented by this engine build.");
    let (refusal, _) = refused(
        &start,
        "{ op: set, target: \"package.dsn#manifest/option:version\", value: \"1.0.0\" }",
        None,
    );
    assert_eq!(refusal, "`package.dsn#manifest/option:version` is read-only.");
    let (refusal, _) = refused(&start, "{ op: remove, target: \"frame\" }", None);
    assert_eq!(refusal, "`frame` is not the identity of a node.");
}

/// 08 §8.2 item 5 and §8.3: `select` selects its target and `open` clears
/// the selection, neither touching the document; `rename` follows the
/// selected thing and `delete` of it leaves nothing selected. A selection
/// that names no thing counts as none.
#[test]
fn the_selection_the_command_leaves() {
    let start = document();
    let (d, selection) = accepted(&start, &format!("{{ op: select, target: \"{FRAME}/label\" }}"), None);
    assert_eq!((&d, selection), (&start, text("screens/home.dsn#home/frame/label")));
    let (d, selection) = accepted(&start, "{ op: select }", Some(FRAME));
    assert_eq!((&d, selection), (&start, Value::None));
    let (d, selection) = accepted(&start, "{ op: open, target: \"templates/chip.dsn\" }", Some(FRAME));
    assert_eq!((&d, selection), (&start, Value::None));
    let (_, selection) = accepted(
        &start,
        &format!("{{ op: rename, target: \"{FRAME}\", name: \"card\" }}"),
        Some(&format!("{FRAME}/label")),
    );
    assert_eq!(selection, text("screens/home.dsn#home/card/label"));
    let (d, selection) =
        accepted(&start, &format!("{{ op: delete, target: \"{FRAME}\" }}"), Some(&format!("{FRAME}/label")));
    assert_eq!(selection, Value::None);
    assert_eq!(file(&d, "screens/home.dsn"), "thing home\n  layout.flow: free\n");
    // A selection of no thing of the document, a canvas node's runtime
    // identity among them, is none.
    for selection in ["screens/home.dsn#home/frame/.label", "screens/home.dsn#home/nowhere"] {
        let command = format!("{{ op: set, target: \"{FRAME}@geometry.size.width\", value: 1 }}");
        let (_, selection) = accepted(&start, &command, Some(selection));
        assert_eq!(selection, Value::None);
    }
    let (refusal, _) = refused(&start, "{ op: open, target: \"screens/nowhere.dsn\" }", None);
    assert_eq!(refusal, "There is no page `screens/nowhere.dsn`.");
    // `create` makes a page, which opens with nothing selected.
    let (d, selection) = accepted(&start, "{ op: create, kind: screen, name: \"about\" }", Some(FRAME));
    assert_eq!(selection, Value::None);
    assert_eq!(file(&d, "screens/about.dsn"), "thing about\n");
}

/// Values that do not fit the function's types fail the call (R7006); the
/// call costs the canonical bytes it checks (05 §14.8 item 1).
#[test]
fn run_command_checks_its_arguments_and_costs_what_it_checks() {
    let start = document();
    let run =
        |command: &str| eval(&[("document", start.clone())], &format!("run-command($document, {command})"));
    assert_eq!(run("{ op: jump }").map_err(|e| e.code), Err("R7006"));
    let not_a_document = eval(&[], "run-command({ language: 1 }, { op: undo })").map_err(|e| e.code);
    assert_eq!(not_a_document, Err("R7006"));
    let mut env = FakeEnv::new().var("document", start.clone());
    run_in(&mut env, "run-command($document, { op: select })").unwrap();
    let selecting = env.steps;
    let mut env = FakeEnv::new().var("document", start);
    run_in(
        &mut env,
        &format!("run-command($document, {{ op: set, target: \"{FRAME}@geometry.size.width\", value: 1 }})"),
    )
    .unwrap();
    let bytes = (MANIFEST.len() + HOME.len() + CHIP.len()) as u64;
    assert!(selecting >= bytes / 16, "{selecting} steps for {bytes} bytes");
    assert!(env.steps >= 2 * (bytes / 16), "the result is checked too: {} steps", env.steps);
}
