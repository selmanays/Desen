//! `run-command` (spec 05 §15.9, 08 §8.1 item 1, §8.3–§8.4): one editor
//! command applied to a document value through the language, as a design
//! that is an editor runs it.

use super::*;

const MANIFEST: &str =
    "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

/// `home` is free and holds a free `frame`, which holds a `label`.
const HOME: &str = "page home\n\nthing home\n  layout.flow: free\n  structure.screen: true\n\n  thing frame\n    layout.flow: free\n\n    thing label\n      content.text.value: \"Hi\"\n";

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
        ("pages/home.dsn", text(HOME)),
        ("pages/chip.dsn", text("page chip\n\nthing chip\n")),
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

const HOME_ROOT: &str = "pages/home.dsn#home";
const FRAME: &str = "pages/home.dsn#home/frame";

#[test]
fn template_commands_keep_definitions_separate_and_rewrite_their_instances() {
    let start = document();
    let (d, _) = accepted(&start, "{ op: create, kind: template }", None);
    assert_eq!(file(&d, "templates/template-1.dsn"), "thing template-1\n  structure.template: true\n");
    assert_eq!(file(&d, "pages/chip.dsn"), "page chip\n\nthing chip\n");
    let (d, _) = accepted(
        &d,
        &format!("{{ op: set, target: \"{FRAME}/label@structure.instance\", value: chip }}"),
        None,
    );
    let (d, selection) = accepted(
        &d,
        "{ op: rename, target: \"templates/chip.dsn\", name: \"tag\" }",
        Some("templates/chip.dsn#chip"),
    );
    assert_eq!(selection, text("templates/tag.dsn#tag"));
    assert_eq!(file(&d, "templates/tag.dsn"), "thing tag\n  structure.template: true\n");
    assert!(file(&d, "pages/home.dsn").contains("structure.instance: tag"));
    assert_eq!(file(&d, "pages/chip.dsn"), "page chip\n\nthing chip\n");
    assert_canonical(&d);
}

/// 08 §8.3 item 4: `area(page)` adds an independent root; `inside(T)` adds
/// its last child; `before(S)` and `after(S)` put it beside S; `add` names it by
/// 08 §8.7 and selects it (08 §8.2 item 5).
#[test]
fn add_bears_a_thing_at_each_placement_and_selects_it() {
    let start = document();
    let (d, selection) =
        accepted(&start, "{ op: add, placement: { at: area, target: \"pages/home.dsn\" } }", None);
    assert_eq!(selection, text("pages/home.dsn#thing-1"));
    assert_eq!(file(&d, "pages/home.dsn"), format!("{HOME}\nthing thing-1\n"));
    assert_canonical(&d);

    let (d, selection) =
        accepted(&d, &format!("{{ op: add, placement: {{ at: inside, target: \"{FRAME}\" }} }}"), None);
    assert_eq!(selection, text("pages/home.dsn#home/frame/thing-1"));
    let (d, selection) =
        accepted(&d, &format!("{{ op: add, placement: {{ at: before, target: \"{FRAME}/label\" }} }}"), None);
    assert_eq!(selection, text("pages/home.dsn#home/frame/thing-2"));
    let (d, selection) =
        accepted(&d, &format!("{{ op: add, placement: {{ at: after, target: \"{FRAME}\" }} }}"), None);
    assert_eq!(selection, text("pages/home.dsn#home/thing-3"));
    assert_eq!(
        file(&d, "pages/home.dsn"),
        "page home\n\nthing home\n  layout.flow: free\n  structure.screen: true\n\n  thing frame\n    layout.flow: free\n\n    thing thing-2\n\n    \
         thing label\n      content.text.value: \"Hi\"\n\n    thing thing-1\n\n  thing thing-3\n\nthing thing-1\n"
    );
    assert_canonical(&d);
    // A page can share a name with a template and hold independent ordinary things.
    let (d, selection) =
        accepted(&d, "{ op: add, placement: { at: area, target: \"pages/chip.dsn\" } }", None);
    assert_eq!(selection, text("pages/chip.dsn#thing-1"));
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
        file(&d, "pages/home.dsn"),
        "page home\n\nthing home\n  layout.flow: free\n  structure.screen: true\n\n  thing frame\n    geometry.position.x: 40\n    geometry.size.width: 120\n    \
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
    assert!(file(&d, "pages/home.dsn").contains("      geometry.size.width: 10 + 20\n"));
    let (d, _) =
        accepted(&d, &format!("{{ op: remove, target: \"{FRAME}/label@geometry.size.width\" }}"), None);
    let (d, selection) = accepted(
        &d,
        &format!("{{ op: remove, target: \"{}\" }}", target("geometry.size.width")),
        Some(FRAME),
    );
    assert_eq!(selection, text(FRAME));
    assert!(!file(&d, "pages/home.dsn").contains("geometry.size.width"));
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
        ("There is no line `pages/home.dsn#home/frame@geometry.size.width`.", 0)
    );
    let (refusal, _) = refused(
        &start,
        "{ op: add, placement: { at: inside, target: \"pages/home.dsn#home/nowhere\" } }",
        None,
    );
    assert_eq!(refusal, "There is no such thing.");
    let (d, selection) = accepted(
        &start,
        &format!("{{ op: add, placement: {{ at: before, target: \"{HOME_ROOT}\" }} }}"),
        None,
    );
    assert_eq!(selection, text("pages/home.dsn#thing-1"));
    assert!(file(&d, "pages/home.dsn").starts_with("page home\n\nthing thing-1\n\nthing home\n"));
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
    for op in ["duplicate", "fix", "undo", "redo"] {
        let command = format!("{{ op: {op}, target: \"{FRAME}\" }}");
        let (refusal, _) = refused(&start, &command, None);
        assert_eq!(refusal, format!("The command `{op}` is not implemented by this engine build."));
    }
    // `add-asset` is implemented and validates its required file placement (08 §8.3).
    let command = format!("{{ op: add-asset, target: \"{FRAME}\" }}");
    let (refusal, _) = refused(&start, &command, None);
    assert_eq!(refusal, "`add-asset` needs a folder.");
    // `create` of a collection is implemented and takes its type (08 §8.3).
    let (refusal, _) = refused(&start, "{ op: create, kind: collection, name: \"spacing\" }", None);
    assert_eq!(refusal, "`create` needs a type node.");
    let entry = format!("{HOME_ROOT}@state.local:$open");
    let (refusal, _) = refused(&start, &format!("{{ op: set, target: \"{entry}\", value: false }}"), None);
    assert_eq!(refusal, format!("`set` on `{entry}` is not implemented by this engine build."));
    let (refusal, _) =
        refused(&start, "{ op: delete, target: \"variables/spacing.dsn#variables/entry:small\" }", None);
    assert_eq!(
        refusal,
        "`delete` on `variables/spacing.dsn#variables/entry:small` is not implemented by this engine build."
    );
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
    assert_eq!((&d, selection), (&start, text("pages/home.dsn#home/frame/label")));
    let (d, selection) = accepted(&start, "{ op: select }", Some(FRAME));
    assert_eq!((&d, selection), (&start, Value::None));
    let (d, selection) = accepted(&start, "{ op: open, target: \"pages/chip.dsn\" }", Some(FRAME));
    assert_eq!((&d, selection), (&start, Value::None));
    let (_, selection) = accepted(
        &start,
        &format!("{{ op: rename, target: \"{FRAME}\", name: \"card\" }}"),
        Some(&format!("{FRAME}/label")),
    );
    assert_eq!(selection, text("pages/home.dsn#home/card/label"));
    let (d, selection) =
        accepted(&start, &format!("{{ op: delete, target: \"{FRAME}\" }}"), Some(&format!("{FRAME}/label")));
    assert_eq!(selection, Value::None);
    assert_eq!(
        file(&d, "pages/home.dsn"),
        "page home\n\nthing home\n  layout.flow: free\n  structure.screen: true\n"
    );
    // A selection of no thing of the document, a canvas node's runtime
    // identity among them, is none.
    for selection in ["pages/home.dsn#home/frame/.label", "pages/home.dsn#home/nowhere"] {
        let command = format!("{{ op: set, target: \"{FRAME}@geometry.size.width\", value: 1 }}");
        let (_, selection) = accepted(&start, &command, Some(selection));
        assert_eq!(selection, Value::None);
    }
    let (refusal, _) = refused(&start, "{ op: open, target: \"pages/nowhere.dsn\" }", None);
    assert_eq!(refusal, "There is no page `pages/nowhere.dsn`.");
    // `create` makes a page, which opens with nothing selected.
    let (d, selection) = accepted(&start, "{ op: create, kind: page, name: \"about\" }", Some(FRAME));
    assert_eq!(selection, Value::None);
    assert_eq!(file(&d, "pages/about.dsn"), "page about\n");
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

/// 05 §15.9: what `run-command` costs does not depend on the engine's
/// caches. Three commands in a row cost the same steps each on a cold
/// cache and on one that has checked every document before. A pin: the
/// cost was the canonical bytes before there was a cache.
#[test]
fn run_command_costs_do_not_depend_on_the_cache() {
    let commands = [
        format!("{{ op: set, target: \"{FRAME}@geometry.size.width\", value: 11 }}"),
        format!("{{ op: set, target: \"{FRAME}@geometry.size.width\", value: 12 }}"),
        format!("{{ op: remove, target: \"{FRAME}@geometry.size.width\" }}"),
    ];
    let steps = || {
        let mut document = document();
        let mut steps = Vec::new();
        for command in &commands {
            let mut env = FakeEnv::new().var("document", document.clone());
            let result = run_in(&mut env, &format!("run-command($document, {command})")).unwrap();
            assert_eq!(field(&result, "refusal"), Value::None, "{command}");
            steps.push(env.steps);
            document = field(&result, "document");
        }
        steps
    };
    let checks = || crate::check::CHECKS.with(std::cell::Cell::get);
    crate::check::clear_cache();
    let cold = steps();
    let before = checks();
    let warm = steps();
    assert_eq!(checks(), before, "every document was checked before");
    assert_eq!(cold, warm);
}

/// `run-command($document, <command>, <selection>, <page>)`: the page open
/// after the command.
fn page_after(document: &Value, command: &str, page: &str) -> (Value, Value) {
    let source = format!("run-command($document, {command}, none, {page})");
    let result =
        eval(&[("document", document.clone())], &source).unwrap_or_else(|e| panic!("{source}: {e:?}"));
    (field(&result, "document"), field(&result, "page"))
}

/// 05 §15.9: `page` is the open page's file, `none` the launch page; the
/// result's `page` is the page open after the command. `open` and `create`
/// open their page, a `rename` of the open page gives its new file, a
/// `delete` of it opens the launch page, and a `set` or a refusal keeps it.
#[test]
fn run_command_gives_the_page_open_after_the_command() {
    let start = document();
    let chip = "\"pages/chip.dsn\"";
    let (_, page) = page_after(&start, "{ op: open, target: \"pages/chip.dsn\" }", "none");
    assert_eq!(page, text("pages/chip.dsn"));
    let (_, page) = page_after(&start, &format!("{{ op: select, target: \"{FRAME}\" }}"), "none");
    assert_eq!(page, text("pages/home.dsn"), "none is the launch page, the entry screen");
    let (_, page) = page_after(&start, "{ op: select }", "\"pages/nowhere.dsn\"");
    assert_eq!(page, text("pages/home.dsn"), "a page the document lacks is the launch page");
    let (_, page) = page_after(&start, "{ op: create, kind: page }", chip);
    assert_eq!(page, text("pages/page-1.dsn"));
    let (_, page) = page_after(&start, "{ op: rename, target: \"pages/chip.dsn\", name: \"tag\" }", chip);
    assert_eq!(page, text("pages/tag.dsn"));
    let (_, page) = page_after(&start, "{ op: rename, target: \"pages/chip.dsn\", name: \"tag\" }", "none");
    assert_eq!(page, text("pages/home.dsn"), "renaming another page keeps the open one");
    let (_, page) = page_after(&start, "{ op: delete, target: \"pages/chip.dsn\" }", chip);
    assert_eq!(page, text("pages/home.dsn"), "deleting the open page opens the launch page");
    let set = format!("{{ op: set, target: \"{FRAME}@geometry.size.width\", value: 1 }}");
    let (d, page) = page_after(&start, &set, chip);
    assert_ne!(d, start);
    assert_eq!(page, text("pages/chip.dsn"));
    let refused = format!("{{ op: set, target: \"{FRAME}@geometry.size.width\", value: \"wide\" }}");
    let (d, page) = page_after(&start, &refused, chip);
    assert_eq!((d, page), (start.clone(), text("pages/chip.dsn")));
    let not_a_text =
        eval(&[("document", start)], "run-command($document, { op: select }, none, 1)").map_err(|e| e.code);
    assert_eq!(not_a_text, Err("R7006"));
}

/// 05 §15.9, 08 §8.7 item 2: `create` and `rename` with no name take the
/// engine's name, the thing's or page's own name ignored.
#[test]
fn create_and_rename_take_the_engines_name_without_one() {
    let start = document();
    let (d, _) = accepted(&start, "{ op: create, kind: page }", None);
    assert_eq!(file(&d, "pages/page-1.dsn"), "page page-1\n");
    let (d, _) = accepted(&d, "{ op: create, kind: page }", None);
    assert_eq!(file(&d, "pages/page-2.dsn"), "page page-2\n");
    let (d, selection) =
        accepted(&d, &format!("{{ op: rename, target: \"{FRAME}\" }}"), Some(&format!("{FRAME}/label")));
    assert_eq!(selection, text("pages/home.dsn#home/thing-1/label"));
    let (d, _) = accepted(&d, "{ op: rename, target: \"pages/chip.dsn\" }", None);
    assert!(file(&d, "pages/page-3.dsn").starts_with("page page-3\n\nthing chip\n"));
    // An instance is named after its template.
    let (d, _) = accepted(
        &d,
        "{ op: set, target: \"pages/home.dsn#home/thing-1/label@structure.instance\", value: chip }",
        None,
    );
    let (d, selection) = accepted(&d, "{ op: rename, target: \"pages/home.dsn#home/thing-1/label\" }", None);
    assert_eq!(selection, Value::None);
    assert!(file(&d, "pages/home.dsn").contains("thing chip-1\n"));
    assert_canonical(&d);
    // A missing target has no engine's name: the rename is refused.
    let (refusal, _) = refused(&start, "{ op: rename, target: \"pages/home.dsn#home/nowhere\" }", None);
    assert_eq!(refusal, "There is no `pages/home.dsn#home/nowhere`.");
}

/// 05 §15.9: `escape-identity` writes one identity part with the escapes
/// of 08 §6.1 item 3, and `run-command` reads a target written with it.
#[test]
fn escape_identity_writes_the_escapes_of_08_6_1() {
    let key = "logic.when($a ? 1 : 2, changes)";
    let escaped = eval(&[], &format!("escape-identity(\"{key}\")")).unwrap();
    assert_eq!(escaped, text("logic.when($a ? 1 %3A 2, changes)"));
    let escaped = eval(&[], "escape-identity(\"a/b:c[d]#e@f%\")").unwrap();
    assert_eq!(escaped, text("a%2Fb%3Ac%5Bd%5D%23e%40f%25"));
    let start = document();
    let vars =
        |document: &Value| [("document", document.clone()), ("frame", text(FRAME)), ("key", text(key))];
    let declared = eval(
        &vars(&start),
        "run-command($document, { op: set, target: \"{$frame}@state.local\", value: parse-value(\"state.local\", \"\\{ $a: boolean = true \\}\").value })",
    )
    .unwrap();
    assert_eq!(field(&declared, "refusal"), Value::None, "{declared:?}");
    let d = field(&declared, "document");
    let written = eval(
        &vars(&d),
        "run-command($document, { op: set, target: \"{$frame}@{escape-identity($key)}\", value: parse-value($key, \"set $a = false\").value })",
    )
    .unwrap();
    assert_eq!(field(&written, "refusal"), Value::None, "{written:?}");
    let d = field(&written, "document");
    assert!(file(&d, "pages/home.dsn").contains("    logic.when($a ? 1 : 2, changes): set $a = false\n"));
    assert_canonical(&d);
}

#[test]
fn page_placement_and_entry_commands_are_available_through_the_language() {
    let start = document();
    let (d, _) = accepted(&start, "{ op: create, kind: page, name: \"work\" }", None);
    assert_eq!(file(&d, "pages/work.dsn"), "page work\n");
    let (d, selection) =
        accepted(&d, "{ op: add, placement: { at: area, target: \"pages/work.dsn\" } }", None);
    assert_eq!(selection, text("pages/work.dsn#thing-1"));
    let (d, _) = accepted(&d, "{ op: place, target: \"pages/work.dsn#thing-1\", x: -40, y: 120 }", None);
    assert_eq!(
        file(&d, "pages/work.dsn"),
        "page work\n  placements: { thing-1: { x: -40, y: 120 } }\n\nthing thing-1\n"
    );
    let (d, _) = accepted(&d, "{ op: set-entry }", None);
    assert!(!file(&d, "package.dsn").contains("entry:"));
    let (d, _) = accepted(&d, "{ op: set-entry, target: \"home\" }", None);
    assert!(file(&d, "package.dsn").contains("entry: home"));
    let (message, _) = refused(&d, "{ op: set-entry, target: \"thing-1\" }", None);
    assert_eq!(message, "`thing-1` is not a screen.");
    assert_canonical(&d);
}

fn native_builder(document: &Value, state: &Value, request: Value) -> Value {
    let result = eval(
        &[("document", document.clone()), ("state", state.clone()), ("request", request)],
        "value-builder($document, $state, $request)",
    );
    assert!(result.is_ok(), "the native builder function is unavailable: {result:?}");
    result.unwrap()
}

fn native_choice(view: &Value, label: &str) -> Value {
    let Value::List(choices) = field(&field(view, "question"), "choices") else {
        panic!("no builder choices")
    };
    choices
        .iter()
        .find(|choice| field(choice, "label") == text(label))
        .map(|choice| field(choice, "id"))
        .unwrap_or_else(|| panic!("{label} not offered: {choices:?}"))
}

fn native_answer(document: &Value, view: &Value, label: &str, literal: Option<&str>) -> Value {
    native_builder(
        document,
        &field(view, "state"),
        record(&[
            ("op", Value::symbol("answer")),
            ("question-id", field(view, "question-id")),
            ("choice", native_choice(view, label)),
            ("text", literal.map_or(Value::None, text)),
        ]),
    )
}

fn native_finish(document: &Value, view: &Value) -> Value {
    native_builder(
        document,
        &field(view, "state"),
        record(&[("op", Value::symbol("finish")), ("question-id", field(view, "question-id"))]),
    )
}

#[test]
fn native_language_builder_produces_an_ordinary_command_without_editing_its_document() {
    let document = document();
    let before = eval(&[("document", document.clone())], "format-package($document)").unwrap();
    let view = native_builder(
        &document,
        &Value::None,
        record(&[
            ("op", Value::symbol("start")),
            ("target", text("pages/home.dsn#home/frame/label@content.text.value")),
        ]),
    );
    assert_eq!(field(&view, "refusal"), Value::None);
    let view = native_answer(&document, &view, "<text>", Some("Built"));
    assert_eq!(field(&view, "question"), Value::None);
    let finished = native_finish(&document, &view);
    assert_eq!(field(&finished, "refusal"), Value::None);
    let command = field(&finished, "command");
    assert!(!matches!(command, Value::None));
    assert_eq!(eval(&[("document", document.clone())], "format-package($document)").unwrap(), before);
    let applied =
        eval(&[("document", document), ("command", command)], "run-command($document, $command)").unwrap();
    assert_eq!(field(&applied, "refusal"), Value::None);
    let files =
        eval(&[("document", field(&applied, "document"))], "format-package($document).files").unwrap();
    assert!(
        matches!(field(&files, "pages/home.dsn"), Value::Text(source) if source.contains("content.text.value: \"Built\""))
    );
}

#[test]
fn native_language_builder_rejects_stale_questions_invalid_literals_and_changed_document_owners() {
    let document = document();
    let view = native_builder(
        &document,
        &Value::None,
        record(&[
            ("op", Value::symbol("start")),
            ("target", text("pages/home.dsn#home/frame@existence.opacity")),
        ]),
    );
    assert_eq!(field(&view, "refusal"), Value::None);
    let state = field(&view, "state");
    let refused = native_builder(
        &document,
        &state,
        record(&[
            ("op", Value::symbol("answer")),
            ("question-id", text("stale")),
            ("choice", native_choice(&view, "<number>")),
            ("text", text("0.5")),
        ]),
    );
    assert!(matches!(field(&refused, "refusal"), Value::Text(_)));
    assert_eq!(field(&refused, "state"), state);
    let refused = native_answer(&document, &view, "<number>", Some("1 + 2"));
    assert!(matches!(field(&refused, "refusal"), Value::Text(_)));
    assert_eq!(field(&refused, "state"), state);
    let completed = native_answer(&document, &view, "<number>", Some("0.5"));
    let changed = run_command(
        &document,
        "{ op: set, target: \"pages/home.dsn#home/frame@existence.opacity\", value: 0.75 }",
        None,
    );
    let changed_document = field(&changed, "document");
    let refused = native_finish(&changed_document, &completed);
    assert!(matches!(field(&refused, "refusal"), Value::Text(_)));
    assert_eq!(field(&refused, "command"), Value::None);
    for request in [
        record(&[
            ("op", Value::symbol("start")),
            ("target", text("pages/home.dsn#missing@content.text.value")),
        ]),
        record(&[("op", Value::symbol("close"))]),
    ] {
        let result = native_builder(&document, &Value::None, request);
        for name in ["target", "type", "draft", "source", "question", "navigation", "question-id", "command"]
        {
            assert_eq!(field(&result, name), Value::None);
        }
    }
    let files = eval(&[("document", changed_document)], "format-package($document).files").unwrap();
    assert!(
        matches!(field(&files, "pages/home.dsn"), Value::Text(source) if source.contains("existence.opacity: 0.75"))
    );
}

#[test]
fn native_language_builder_uses_the_existing_reference_operand_and_call_frames() {
    let document = document();
    let view = native_builder(
        &document,
        &Value::None,
        record(&[
            ("op", Value::symbol("start")),
            ("target", text("pages/home.dsn#home/frame/label@content.text.value")),
        ]),
    );
    let browsing =
        native_builder(&document, &field(&view, "state"), record(&[("op", Value::symbol("references"))]));
    let navigation = field(&browsing, "navigation");
    let browser = field(&navigation, "browser");
    let Value::List(operations) = field(&browser, "operations") else { panic!("no native operations") };
    let operation = operations.iter().find(|operation| matches!(field(operation, "label"), Value::Text(label) if label.starts_with("call trim(")))
        .map(|operation| field(operation, "id")).expect("the ordinary trim operation");
    let operand = native_builder(
        &document,
        &field(&view, "state"),
        record(&[
            ("op", Value::symbol("reference-operation")),
            ("question-id", field(&view, "question-id")),
            ("operation", operation),
            ("path", list(Vec::new())),
        ]),
    );
    let ready = native_answer(&document, &operand, "<text>", Some("  Native  "));
    let used = native_builder(
        &document,
        &field(&ready, "state"),
        record(&[
            ("op", Value::symbol("use-reference")),
            ("question-id", field(&ready, "question-id")),
            ("path", list(Vec::new())),
        ]),
    );
    assert_eq!(field(&used, "question"), Value::None);
    let finished = native_finish(&document, &used);
    assert_eq!(field(&finished, "refusal"), Value::None);
    let applied = eval(
        &[("document", document), ("command", field(&finished, "command"))],
        "run-command($document, $command)",
    )
    .unwrap();
    assert_eq!(field(&applied, "refusal"), Value::None);
    let files =
        eval(&[("document", field(&applied, "document"))], "format-package($document).files").unwrap();
    assert!(
        matches!(field(&files, "pages/home.dsn"), Value::Text(source) if source.contains("trim(\"  Native  \" )") || source.contains("trim(\"  Native  \")"))
    );
}

fn metered_builder(document: &Value, state: &Value, request: Value, budget: u64) -> (EvalResult<Value>, u64) {
    let mut env = FakeEnv::new();
    env.budget = budget;
    env.vars.insert("document".into(), document.clone());
    env.vars.insert("state".into(), state.clone());
    env.vars.insert("request".into(), request);
    let result = run_in(&mut env, "value-builder($document, $state, $request)");
    (result, env.steps)
}

fn metered_start(document: &Value) -> Value {
    let (result, _) = metered_builder(
        document,
        &Value::None,
        record(&[
            ("op", text("start")),
            ("target", text("pages/home.dsn#home/frame/label@content.text.value")),
        ]),
        u64::MAX,
    );
    assert!(result.is_ok(), "native builder start failed: {result:?}");
    result.unwrap()
}

fn metered_text_answer(view: &Value, literal: &str) -> Value {
    let Value::List(choices) = field(&field(view, "question"), "choices") else { panic!("no choices") };
    let choice = choices
        .iter()
        .find(|choice| field(choice, "label") == text("<text>"))
        .map(|choice| field(choice, "id"))
        .expect("typed text input");
    record(&[
        ("op", text("answer")),
        ("question-id", field(view, "question-id")),
        ("choice", choice),
        ("text", text(literal)),
    ])
}

fn metered_finish(view: &Value) -> Value {
    record(&[("op", text("finish")), ("question-id", field(view, "question-id"))])
}

#[test]
fn native_builder_nested_answer_text_contributes_real_work_units() {
    let document = document();
    let start = metered_start(&document);
    let small = "x".repeat(64);
    let large = "x".repeat(65_536);
    let (short, short_steps) =
        metered_builder(&document, &field(&start, "state"), metered_text_answer(&start, &small), u64::MAX);
    assert!(short.is_ok(), "{short:?}");
    let (long, long_steps) =
        metered_builder(&document, &field(&start, "state"), metered_text_answer(&start, &large), u64::MAX);
    assert!(long.is_ok(), "{long:?}");
    let text_work = ((large.len() - small.len()) as u64).div_ceil(16);
    assert!(
        long_steps >= short_steps + text_work,
        "nested answer work disappeared: short={short_steps}, long={long_steps}, text={text_work}"
    );
    let (limited, _) =
        metered_builder(&document, &field(&start, "state"), metered_text_answer(&start, &large), short_steps);
    assert_eq!(limited.unwrap_err().code, "R7201");
}

#[test]
fn native_builder_work_and_budget_are_identical_for_warm_clear_and_evicted_state() {
    let document = document();
    let start = metered_start(&document);
    let literal = "x".repeat(65_536);
    let (ready, _) =
        metered_builder(&document, &field(&start, "state"), metered_text_answer(&start, &literal), u64::MAX);
    let ready = ready.unwrap();
    let state = field(&ready, "state");
    let (warm, warm_steps) = metered_builder(&document, &state, metered_finish(&ready), u64::MAX);
    let warm = warm.unwrap();
    assert!(
        warm_steps >= (literal.len() as u64).div_ceil(16),
        "Finish omitted transcript/generated text work: {warm_steps}"
    );
    crate::editor::clear_cache();
    let (cold, cold_steps) = metered_builder(&document, &state, metered_finish(&ready), u64::MAX);
    assert_eq!(cold.unwrap(), warm);
    assert_eq!(cold_steps, warm_steps);
    let (hit, hit_steps) = metered_builder(&document, &state, metered_finish(&ready), u64::MAX);
    assert_eq!(hit.unwrap(), warm);
    assert_eq!(hit_steps, warm_steps);
    // Each fresh immutable top-level record occupies the existing four-entry
    // prepared cache; five inputs evict the retained document without a new limit.
    for _ in 0..5 {
        let Value::Record(fields) = &document else { panic!("no document record") };
        let foreign = Value::record((**fields).clone());
        metered_start(&foreign);
    }
    let (evicted, evicted_steps) = metered_builder(&document, &state, metered_finish(&ready), u64::MAX);
    assert_eq!(evicted.unwrap(), warm);
    assert_eq!(evicted_steps, warm_steps);
    for clear in [false, true] {
        if clear {
            crate::editor::clear_cache();
        }
        let (limited, spent) = metered_builder(&document, &state, metered_finish(&ready), warm_steps - 1);
        assert_eq!(limited.unwrap_err().code, "R7201");
        assert_eq!(spent, warm_steps);
    }
}

#[test]
fn native_builder_rejects_generated_source_over_the_native_text_limit_after_escaping() {
    let document = document();
    let start = metered_start(&document);
    // Input is below the real limit; every quote needs escaping in source.
    let literal = "\"".repeat(super::super::limits::TEXT_CODE_POINTS / 2 + 1);
    assert!(literal.chars().count() < super::super::limits::TEXT_CODE_POINTS);
    let (result, _) =
        metered_builder(&document, &field(&start, "state"), metered_text_answer(&start, &literal), u64::MAX);
    assert!(result.is_err(), "escaped source exceeded the native text limit but was accepted");
    assert_eq!(result.unwrap_err().code, "R7007");
}

#[test]
fn native_builder_replay_rejects_the_same_unknown_fields_as_a_live_request() {
    let document = document();
    let start = metered_start(&document);
    let request = metered_text_answer(&start, "Built");
    let (ready, _) = metered_builder(&document, &field(&start, "state"), request.clone(), u64::MAX);
    let ready = ready.unwrap();
    let Value::Record(fields) = request else { panic!("no request") };
    let mut forged_step = (*fields).clone();
    forged_step.insert("unexpected".into(), text("must be rejected"));
    let forged_step = Value::record(forged_step);
    let Value::Record(state) = field(&ready, "state") else { panic!("no state") };
    let mut forged = (*state).clone();
    forged.insert("steps".into(), list(vec![forged_step.clone()]));
    crate::editor::clear_cache();
    let (replayed, _) = metered_builder(&document, &Value::record(forged), metered_finish(&ready), u64::MAX);
    assert_eq!(replayed.expect_err("replay accepted an unknown request field").code, "R7005");
    let (live, _) = metered_builder(&document, &field(&start, "state"), forged_step, u64::MAX);
    assert_eq!(live.unwrap_err().code, "R7005");
}

#[test]
fn native_document_zero_records_are_expressions_that_evaluate_nested_time() {
    use crate::syntax::node::Node;
    let package = crate::eval::package_map::written_value(&document()).unwrap().package;
    let ty = crate::syntax::parse_type("{ at: time, nested: { at: time, optional: text? }, label: text }")
        .unwrap();
    // Exercise the existing native producer through its pre-existing entry API.
    let document = crate::editor::zero_entry(&package, &ty).unwrap();
    assert!(
        matches!(document.as_node(), Some(Node::Record { .. })),
        "a record containing a time call is an expression, not a plain runtime record"
    );
    let source = crate::syntax::format_value("value", &document, true).unwrap();
    let reparsed = crate::syntax::parse_value("value", &source).unwrap();
    assert_eq!(reparsed, document, "the native document zero must already have the parser's representation");
    let evaluated = evaluate(&document, &mut Locals::new(), &mut FakeEnv::new()).unwrap();
    assert_eq!(field(&evaluated, "at"), Value::Time(0.0));
    assert_eq!(field(&field(&evaluated, "nested"), "at"), Value::Time(0.0));
    assert_eq!(field(&field(&evaluated, "nested"), "optional"), Value::None);
    assert_eq!(field(&evaluated, "label"), text(""));

    let plain_type = crate::syntax::parse_type("{ count: number }").unwrap();
    let plain = crate::editor::zero_entry(&package, &plain_type).unwrap();
    assert!(matches!(plain, Value::Record(_)), "literal-only records stay plain");
}

#[test]
fn run_command_required_record_zero_is_canonical_and_computes_its_time_fields() {
    use crate::syntax::node::Node;

    let files = record(&[
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(HOME)),
        (
            "templates/clock.dsn",
            text(
                "thing clock\n  structure.template: true\n  structure.parameters: { $value: { at: time, nested: { at: time } } }\n",
            ),
        ),
    ]);
    let parsed = eval(&[("files", files)], "parse-package($files)").unwrap();
    assert_eq!(field(&parsed, "diagnostics"), list(Vec::new()));
    let start = field(&parsed, "document");
    let (document, _) = accepted(
        &start,
        &format!("{{ op: set, target: \"{FRAME}/label@structure.instance\", value: clock }}"),
        None,
    );
    assert_canonical(&document);
    let written = crate::eval::package_map::written_value(&document)
        .unwrap_or_else(|_| panic!("the accepted command must return a document"));
    let page = &written.package.pages["home"];
    let instance = page.trees[0].things.iter().find(|thing| thing.name == "label").unwrap();
    let argument = &instance.arguments["value"].value;
    assert!(matches!(argument.as_node(), Some(Node::Record { .. })));
    let value = evaluate(argument, &mut Locals::new(), &mut FakeEnv::new()).unwrap();
    assert_eq!(field(&value, "at"), Value::Time(0.0));
    assert_eq!(field(&field(&value, "nested"), "at"), Value::Time(0.0));
    let checked = eval(&[("document", document)], "check($document).diagnostics").unwrap();
    assert_eq!(checked, list(Vec::new()));
}

thread_local! {
    static NATIVE_BUDGET_STEPS: std::cell::RefCell<Vec<(u64, usize, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn observe_native_budget(cost: u64) {
    let checks = crate::check::CHECKS.with(std::cell::Cell::get);
    let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
    NATIVE_BUDGET_STEPS.with(|events| events.borrow_mut().push((cost, checks, prints)));
}

#[test]
fn native_builder_budget_interrupts_bounded_shared_dags_before_native_work() {
    let document = document();
    for depth in [10, 12] {
        let mut dag = Value::None;
        for _ in 0..depth {
            dag = Value::list(vec![dag.clone(), dag.clone()]);
        }
        for warm in [false, true] {
            crate::editor::clear_cache();
            crate::check::clear_cache();
            if warm {
                metered_start(&document);
            }
            let checks = crate::check::CHECKS.with(std::cell::Cell::get);
            let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
            NATIVE_BUDGET_STEPS.with(|events| events.borrow_mut().clear());
            let request = record(&[
                ("op", text("start")),
                ("path", dag.clone()),
                ("target", text("pages/home.dsn#home/frame/label@content.text.value")),
            ]);
            let mut env = FakeEnv::new();
            env.budget = 64;
            env.step_observer = Some(observe_native_budget);
            env.vars.insert("document".into(), document.clone());
            env.vars.insert("state".into(), Value::None);
            env.vars.insert("request".into(), request);
            let result = run_in(&mut env, "value-builder($document, $state, $request)");
            assert_eq!(result.unwrap_err().code, "R7201");
            let events = NATIVE_BUDGET_STEPS.with(|events| events.borrow().clone());
            assert!(
                events.iter().all(|(cost, _, _)| *cost <= 64),
                "depth{depth}/warm{warm}: a late bulk fee ran after native work: {events:?}"
            );
            assert!(
                events.iter().all(|(_, c, p)| *c == checks && *p == prints),
                "depth{depth}/warm{warm}: format/check work ran before the budget stopped traversal: {events:?}"
            );
            assert_eq!(crate::check::CHECKS.with(std::cell::Cell::get), checks);
            assert_eq!(crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get), prints);
        }
    }
}

fn native_metadata_close(document: &Value, node: crate::syntax::node::Node) -> EvalResult<Value> {
    let request = record(&[("op", text("close")), ("path", crate::syntax::node::expr(node))]);
    metered_builder(document, &Value::None, request, u64::MAX).0
}

#[test]
fn native_builder_validates_text_in_var_names_record_keys_and_lambda_params() {
    use crate::syntax::node::Node;
    let document = document();
    let long: std::rc::Rc<str> = "x".repeat(super::super::limits::TEXT_CODE_POINTS + 1).into();
    for node in [
        Node::Var { name: long.clone() },
        Node::Record { entries: vec![(long.clone(), Value::None)] },
        Node::Lambda { params: vec![long.clone()], body: Value::None },
    ] {
        assert_eq!(
            native_metadata_close(&document, node).expect_err("native metadata text escaped its limit").code,
            "R7007"
        );
    }
}

#[test]
fn native_builder_validates_valueless_declaration_names_keys_and_ranges() {
    use crate::syntax::node::{DeclEntry, EventDecl, Node};
    let document = document();
    let long: std::rc::Rc<str> = "x".repeat(super::super::limits::TEXT_CODE_POINTS + 1).into();
    for entry in [
        DeclEntry { name: long.clone(), ty: None, value: None, key: None, range: None },
        DeclEntry { name: "x".into(), ty: None, value: None, key: Some(long.clone()), range: None },
        DeclEntry { name: "x".into(), ty: None, value: None, key: None, range: Some(long.clone()) },
    ] {
        assert_eq!(
            native_metadata_close(&document, Node::Declarations { entries: vec![entry] })
                .expect_err("valueless declaration metadata escaped its text limit")
                .code,
            "R7007"
        );
    }
    assert_eq!(
        native_metadata_close(
            &document,
            Node::EventDeclarations { entries: vec![EventDecl { name: long, payload: None },] }
        )
        .expect_err("payloadless event name escaped its text limit")
        .code,
        "R7007"
    );
}

#[test]
fn native_builder_applies_the_limit_to_match_arms_without_flattening_their_fields() {
    use crate::syntax::node::{MatchArm, MatchSubject, Node};
    let document = document();
    // Each native arm has two Value fields. The real arms list is within its
    // limit even though flattening those fields would exceed one collection.
    let count = super::super::limits::COLLECTION_ENTRIES / 2 + 1;
    let arms = vec![MatchArm { pattern: Value::Boolean(true), value: Value::None }; count];
    let result = native_metadata_close(&document, Node::Match { subject: MatchSubject::Guard, arms });
    assert!(result.is_ok(), "the actual native arms list was falsely rejected: {result:?}");
}

#[test]
fn native_builder_counts_valueless_declarations_as_their_actual_native_list() {
    use crate::syntax::node::{DeclEntry, Node};
    let document = document();
    let entries = vec![
        DeclEntry { name: "x".into(), ty: None, value: None, key: None, range: None };
        super::super::limits::COLLECTION_ENTRIES + 1
    ];
    let result = native_metadata_close(&document, Node::Declarations { entries });
    assert_eq!(
        result.expect_err("valueless declarations disappeared from the collection count").code,
        "R7007"
    );
}

fn direct_builder_inputs(document: &Value, state: &Value, request: &Value) -> u64 {
    let mut accept = |_| Ok(());
    let mut work = super::super::limits::ValueWork::new(&mut accept);
    work.validate(state).unwrap();
    work.validate(request).unwrap();
    work.validate(document).unwrap();
    work.total() + 1
}

fn native_value_cost(value: &Value) -> u64 {
    let mut accept = |_| Ok(());
    let mut work = super::super::limits::ValueWork::new(&mut accept);
    work.validate(value).unwrap()
}

fn direct_metered_builder(
    document: &Value,
    state: &Value,
    request: &Value,
    budget: u64,
) -> (EvalResult<(Value, u64)>, u64) {
    let mut spent = 0_u64;
    let result = crate::editor::value_builder(document, state, request, &mut |cost| {
        observe_native_budget(cost);
        spent = spent.checked_add(cost).ok_or_else(|| EvalError::new("R7201", "Test budget overflows."))?;
        if spent > budget { Err(EvalError::new("R7201", "Test native budget exhausted.")) } else { Ok(()) }
    });
    (result, spent)
}

#[test]
fn native_builder_cold_preparation_stops_inside_canonical_print_before_check() {
    let document = document();
    let request = record(&[
        ("op", text("start")),
        ("target", text("pages/home.dsn#home/frame/label@content.text.value")),
    ]);
    let input_cost = direct_builder_inputs(&document, &Value::None, &request);
    crate::editor::clear_cache();
    crate::check::clear_cache();
    let checks = crate::check::CHECKS.with(std::cell::Cell::get);
    let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
    NATIVE_BUDGET_STEPS.with(|events| events.borrow_mut().clear());
    // All input traversal is affordable. The next real canonical source
    // chunk is not: the cold checker must not start before its byte fee.
    let (result, _) = direct_metered_builder(&document, &Value::None, &request, input_cost);
    assert_eq!(result.unwrap_err().code, "R7201");
    let events = NATIVE_BUDGET_STEPS.with(|events| events.borrow().clone());
    assert_eq!(
        crate::check::CHECKS.with(std::cell::Cell::get),
        checks,
        "cold preparation checked the document before charging its canonical source: {events:?}"
    );
    let final_prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
    assert!(
        final_prints <= prints + 1,
        "the depleted budget allowed whole-package formatting: before={prints}, after={final_prints}, events={events:?}"
    );
    assert!(events.iter().all(|(_, actual_checks, _)| *actual_checks == checks));
}

#[test]
fn native_builder_new_literal_source_is_budgeted_before_its_native_candidate_check() {
    let document = document();
    let start_request = record(&[
        ("op", text("start")),
        ("target", text("pages/home.dsn#home/frame/label@content.text.value")),
    ]);
    crate::editor::clear_cache();
    let (started, _) = direct_metered_builder(&document, &Value::None, &start_request, u64::MAX);
    let (start, start_cost) = started.unwrap();
    let state = field(&start, "state");
    // The native transcript history excludes current argument and final
    // result validation, and includes its initial canonical document read.
    let history = start_cost
        - direct_builder_inputs(&document, &Value::None, &start_request)
        - native_value_cost(&start);
    let written = super::super::package_map::written_value(&document).unwrap();
    let native_editor = crate::editor::Editor::new(&written.package);
    let native_builder =
        native_editor.builder_at("pages/home.dsn#home/frame/label@content.text.value", None).unwrap();
    let document_cost = native_editor.canonical_bytes().unwrap().div_ceil(16);
    let literal = "\"".repeat(8192);
    let request = metered_text_answer(&start, &literal);
    let small_answer = record(&[("choice", field(&request, "choice")), ("text", text("small"))]);
    // Same native operation, with a small successful literal, gives the
    // actual checker/formatter count including offered-choice validation.
    crate::check::clear_cache();
    let checks = crate::check::CHECKS.with(std::cell::Cell::get);
    let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
    native_builder.answer_value(&small_answer).unwrap();
    let full_checks = crate::check::CHECKS.with(std::cell::Cell::get) - checks;
    let full_prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get) - prints;
    assert!(full_checks > 0 && full_prints > 0);

    // The current input, verified native history, old draft, and complete
    // new literal traversal all fit. Only eight source units remain, so
    // the native escaping producer must stop before the new candidate's
    // full checker sees that literal. No source-length estimate is used.
    let budget = direct_builder_inputs(&document, &state, &request)
        + history
        + document_cost
        + 2
        + native_value_cost(&field(&start, "draft"))
        + native_value_cost(&text(&literal))
        + 8;
    crate::check::clear_cache();
    let checks = crate::check::CHECKS.with(std::cell::Cell::get);
    let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
    NATIVE_BUDGET_STEPS.with(|events| events.borrow_mut().clear());
    let (result, _) = direct_metered_builder(&document, &state, &request, budget);
    assert_eq!(result.unwrap_err().code, "R7201");
    let actual_checks = crate::check::CHECKS.with(std::cell::Cell::get) - checks;
    let actual_prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get) - prints;
    let events = NATIVE_BUDGET_STEPS.with(|events| events.borrow().clone());
    assert!(
        actual_checks < full_checks && actual_prints < full_prints,
        "new literal reached its native candidate checker before its source fee: checks={actual_checks}/{full_checks}, prints={actual_prints}/{full_prints}, events={events:?}"
    );
}

fn a2_expected_error(result: EvalResult<Value>) -> EvalError {
    match result {
        Err(error) => error,
        Ok(_) => panic!("The native call unexpectedly accepted the input."),
    }
}

fn a2_token_files(source: &str) -> Value {
    record(&[("tokens.json", text(source))])
}
const A2_FORMAT: &str =
    r#"{"space":{"$type":"number","small":{"$value":4},"alias":{"$value":"{space.small}"}}}"#;
fn a2_import(document: &Value, files: Value) -> EvalResult<Value> {
    eval(
        &[("document", document.clone()), ("files", files)],
        "token-import($document, $files, \"tokens.json\")",
    )
}
fn a2_token_capability() {
    let result = a2_import(&document(), a2_token_files(A2_FORMAT));
    assert!(result.is_ok(), "BASE capability boundary: token-import is absent: {result:?}");
}
fn a2_codec_meter(document: &Value, files: Value, budget: u64) -> (EvalResult<Value>, u64) {
    let mut env = FakeEnv::new();
    env.budget = budget;
    env.vars.insert("document".into(), document.clone());
    env.vars.insert("files".into(), files);
    let result = run_in(&mut env, "token-import($document, $files, \"tokens.json\")");
    (result, env.steps)
}

#[test]
fn native_token_codec_and_capabilities_are_registered_from_real_typed_schema_inputs() {
    for name in ["token-import", "token-export"] {
        let path = format!("logic.functions.document.{name}");
        let entry = crate::schema::entry(&path);
        assert!(entry.is_some(), "BASE must fail at missing native typed catalogue row: {path}");
        let ty = entry.unwrap().ty.unwrap();
        assert!(ty.contains("desen::Package") && ty.contains("desen::Diagnostic"), "{ty}");
    }
    let builder = crate::schema::entry("logic.functions.document.value-builder").unwrap();
    assert!(builder.ty.unwrap().contains("capabilities: any"));
    let review = a2_import(&document(), a2_token_files(A2_FORMAT)).unwrap();
    assert_eq!(field(&review, "diagnostics"), list(vec![]));
}

#[test]
fn native_token_codec_returns_ordinary_commands_preserves_alias_and_never_edits_input() {
    let original = document();
    let before = original.clone();
    let result = a2_import(&original, a2_token_files(A2_FORMAT));
    assert!(result.is_ok(), "BASE native codec capability boundary: {result:?}");
    let review = result.unwrap();
    assert_eq!(original, before);
    assert_eq!(field(&review, "diagnostics"), list(vec![]));
    let accepted = eval(
        &[("document", original.clone()), ("commands", field(&review, "commands"))],
        "run-commands($document, $commands)",
    )
    .unwrap();
    assert_eq!(field(&accepted, "refusal"), Value::None);
    let after = field(&accepted, "document");
    let source = file(&after, "variables/space.dsn");
    assert!(source.contains("small: 4") && source.contains("alias: var(space.small)"), "{source}");
    let exported = eval(&[("document", after)], "token-export($document, [\"space\"])").unwrap();
    assert_eq!(field(&exported, "diagnostics"), list(vec![]));
    assert!(matches!(field(&exported,"tokens"),Value::Text(t) if t.contains("{space.small}")));
    assert_eq!(field(&exported, "resolver"), Value::None);
    assert_eq!(original, before);
}

#[test]
fn native_token_codec_uses_only_supplied_granted_utf8_and_returns_located_refusals() {
    a2_token_capability();
    let original = document();
    let valid = crate::value::FileRef::new("ignored.json", "application/json", A2_FORMAT.as_bytes().to_vec());
    let review = a2_import(&original, record(&[("tokens.json", Value::File(valid))])).unwrap();
    assert_eq!(field(&review, "diagnostics"), list(vec![]));
    let invalid = crate::value::FileRef::new("tokens.json", "application/json", vec![0xff, 0xfe]);
    let review = a2_import(&original, record(&[("tokens.json", Value::File(invalid))])).unwrap();
    assert_eq!(field(&review, "commands"), list(vec![]));
    let Value::List(found) = field(&review, "diagnostics") else { panic!("diagnostics") };
    assert!(
        found.iter().any(|d| field(d, "code") == text("D4601") && field(d, "file") == text("tokens.json"))
    );
    let missing = a2_import(&original, record(&[])).unwrap();
    assert_eq!(field(&missing, "commands"), list(vec![]));
    assert!(!matches!(field(&missing,"diagnostics"),Value::List(v) if v.is_empty()));
    let bad = a2_import(&original, record(&[("tokens.json", Value::Number(3.0))]));
    assert_eq!(a2_expected_error(bad).code, "R7006");
    let both = eval(
        &[("document", original), ("files", a2_token_files(A2_FORMAT))],
        "token-import($document, $files, \"tokens.json\", \"tokens.json\")",
    );
    assert_eq!(a2_expected_error(both).code, "R7005");
}

#[test]
fn native_token_codec_charges_actual_nested_document_source_and_budget_on_warm_calls() {
    a2_token_capability();
    let small = document();
    let (large, _) = accepted(
        &small,
        "{ op: set, target: \"pages/home.dsn#home/frame/label@content.text.value\", value: \"long\" }",
        None,
    );
    let mut written = crate::eval::package_map::written_value(&large).unwrap();
    let tree = &mut written.package.pages.get_mut("home").unwrap().trees[0];
    let label = tree.things.iter_mut().find(|t| t.name == "label").unwrap();
    label.properties.iter_mut().find(|(key, _)| key == "content.text.value").unwrap().1.value =
        text(&"x".repeat(65_536));
    let files = crate::syntax::format_package(&written.package);
    let files =
        Value::record(files.into_iter().map(|(path, source)| (Rc::from(path), text(&source))).collect());
    let parsed = eval(&[("files", files)], "parse-package($files)").unwrap();
    let large = field(&parsed, "document");
    let (a, small_work) = a2_codec_meter(&small, a2_token_files(A2_FORMAT), u64::MAX);
    assert!(a.is_ok(), "{a:?}");
    let (b, large_work) = a2_codec_meter(&large, a2_token_files(A2_FORMAT), u64::MAX);
    assert!(b.is_ok(), "{b:?}");
    // Uncorrected integration02 counts Written.files, which excludes authored
    // canonical source. Its two work counts are equal at this assertion.
    assert!(
        large_work >= small_work + 4096,
        "nested/canonical source disappeared: {small_work} -> {large_work}"
    );
    let (_, warm_work) = a2_codec_meter(&large, a2_token_files(A2_FORMAT), u64::MAX);
    assert_eq!(warm_work, large_work);
    let (limited, _) = a2_codec_meter(&large, a2_token_files(A2_FORMAT), small_work);
    assert_eq!(a2_expected_error(limited).code, "R7201");
    assert_eq!(small, document());
}

#[test]
fn native_token_codec_enforces_real_nested_transport_limits_before_codec_projection() {
    a2_token_capability();
    let original = document();
    let huge = text(&"x".repeat(super::super::limits::TEXT_CODE_POINTS + 1));
    let mut input = match original.clone() {
        Value::Record(record) => (*record).clone(),
        _ => panic!("document"),
    };
    input.insert("unrelated-transport".into(), record(&[("nested", huge)]));
    // This field is ignored by package projection in the uncorrected adapter;
    // complete native input validation must still preserve R7007.
    let result = a2_import(&Value::record(input), a2_token_files(A2_FORMAT));
    assert_eq!(a2_expected_error(result).code, "R7007");
    let oversized = Value::list(vec![text("space"); super::super::limits::COLLECTION_ENTRIES + 1]);
    let result = eval(&[("document", original), ("names", oversized)], "token-export($document, $names)");
    assert_eq!(a2_expected_error(result).code, "R7007");
}

#[test]
fn native_token_export_checks_escaped_output_text_and_keeps_empty_selection_explicit() {
    a2_token_capability();
    let original = document();
    let review = a2_import(&original, a2_token_files(A2_FORMAT)).unwrap();
    let accepted = eval(
        &[("document", original), ("commands", field(&review, "commands"))],
        "run-commands($document, $commands)",
    )
    .unwrap();
    let mut source = crate::eval::package_map::written_value(&field(&accepted, "document")).unwrap();
    source.package.variables.get_mut("space").unwrap().meta.description =
        Some(crate::syntax::document::Member::new(text(
            &"\"".repeat(super::super::limits::TEXT_CODE_POINTS / 2 + 1),
        )));
    // Build a document with the real package writer; source text may itself
    // exceed the limit, so either native source or output enforcement refuses.
    let accepted_document = field(&accepted, "document");
    let Value::Record(original) = accepted_document else { panic!("document") };
    let huge = crate::eval::package_map::with_package(&original, &source.package);
    let result = eval(&[("document", huge)], "token-export($document, [\"space\"])");
    assert_eq!(a2_expected_error(result).code, "R7007");
    let empty = eval(&[("document", field(&accepted, "document"))], "token-export($document, [])").unwrap();
    assert_eq!(field(&empty, "collections"), list(vec![]));
    assert_eq!(field(&empty, "diagnostics"), list(vec![]));
}

#[test]
fn native_builder_capability_catalogue_is_readonly_and_is_the_actual_operation_owner() {
    let document = document();
    let result =
        eval(&[("document", document.clone())], "value-builder($document, none, { op: capabilities })");
    assert!(result.is_ok(), "BASE/packet10 boundary: native capability operation is absent: {result:?}");
    let view = result.unwrap();
    let caps = field(&view, "capabilities");
    assert_eq!(field(&caps, "function"), text("value-builder"));
    assert_eq!(field(&caps, "state_owner"), text("immutable-document"));
    let Value::List(operations) = field(&caps, "operations") else { panic!("operations") };
    let required = [
        "capabilities",
        "start",
        "answer",
        "references",
        "use-reference",
        "reference-operation",
        "reference-back",
        "reference-cancel",
        "finish",
        "close",
    ];
    assert_eq!(operations.len(), required.len());
    for operation in required {
        assert!(operations.iter().any(|v| v == &text(operation)), "{operation}");
    }
    assert_eq!(field(&view, "command"), Value::None);
    assert_eq!(field(&view, "state"), Value::None);
    assert_eq!(document, super::command::document());
}

#[test]
fn native_builder_capability_discovery_preserves_active_state_and_checks_ignored_transport() {
    let document = document();
    let caps =
        eval(&[("document", document.clone())], "value-builder($document, none, { op: capabilities })");
    assert!(caps.is_ok(), "BASE/packet10 capability boundary: {caps:?}");
    let start=eval(&[("document",document.clone())],"value-builder($document, none, { op: start, target: \"pages/home.dsn#home/frame/label@content.text.value\" })").unwrap();
    assert_eq!(field(&start, "capabilities"), Value::None);
    let state = field(&start, "state");
    let request = record(&[("op", text("capabilities"))]);
    let caps = eval(
        &[("document", document.clone()), ("state", state.clone()), ("request", request)],
        "value-builder($document, $state, $request)",
    )
    .unwrap();
    let returned_state = field(&caps, "state");
    assert_eq!(returned_state, state, "capabilities must round-trip the supplied journal");
    let (Value::Record(before), Value::Record(after)) = (&state, &returned_state) else {
        panic!("active state")
    };
    assert!(Rc::ptr_eq(before, after), "read-only discovery must retain the exact immutable state owner");
    let choices = field(&field(&start, "question"), "choices");
    let Value::List(choices) = choices else { panic!("choices") };
    let input = choices.iter().find(|choice| field(choice, "label") == text("<text>")).unwrap();
    let answer = record(&[
        ("op", text("answer")),
        ("question-id", field(&start, "question-id")),
        ("choice", field(input, "id")),
        ("text", text("Still active")),
    ]);
    let answered = eval(
        &[("document", document.clone()), ("state", returned_state), ("request", answer)],
        "value-builder($document, $state, $request)",
    )
    .unwrap();
    assert_eq!(field(&answered, "refusal"), Value::None);
    let invalid = record(&[
        ("op", text("capabilities")),
        ("text", text(&"x".repeat(super::super::limits::TEXT_CODE_POINTS + 1))),
    ]);
    let refused = eval(
        &[("document", document), ("state", state), ("request", invalid)],
        "value-builder($document, $state, $request)",
    );
    // integration02's uncorrected capabilities ignored this nested text.
    assert_eq!(a2_expected_error(refused).code, "R7007");
    let name = Rc::from("x".repeat(super::super::limits::TEXT_CODE_POINTS + 1));
    let document = super::command::document();
    let request = record(&[
        ("op", text("capabilities")),
        ("text", Value::expr(crate::syntax::node::Node::TNamed { package: None, name })),
    ]);
    let result =
        eval(&[("document", document), ("request", request)], "value-builder($document, none, $request)");
    assert_eq!(a2_expected_error(result).code, "R7007");
}

thread_local! {
    static A2_WORK_EVENTS: std::cell::RefCell<Vec<(u64,usize,usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}
fn a2_observe_work(cost: u64) {
    let checks = crate::check::CHECKS.with(std::cell::Cell::get);
    let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
    A2_WORK_EVENTS.with(|events| events.borrow_mut().push((cost, checks, prints)));
}
fn a2_work_call(
    document: &Value,
    payload: Value,
    source: &str,
    budget: u64,
    observe: bool,
) -> (EvalResult<Value>, u64) {
    let mut env = FakeEnv::new();
    env.budget = budget;
    if observe {
        env.step_observer = Some(a2_observe_work);
    }
    env.vars.insert("document".into(), document.clone());
    env.vars.insert("payload".into(), payload);
    let result = run_in(&mut env, source);
    (result, env.steps)
}
fn a2_work_capability() {
    a2_token_capability();
    let caps = eval(&[("document", document())], "value-builder($document, none, { op: capabilities })");
    assert!(caps.is_ok(), "BASE/packet18-without-capability boundary: {caps:?}");
}
fn a2_work_dag(depth: usize) -> Value {
    let mut value = Value::None;
    for _ in 0..depth {
        value = Value::list(vec![value.clone(), value]);
    }
    value
}
fn a2_work_expanded(value: &Value) -> Value {
    match value {
        Value::List(items) => Value::list(items.iter().map(a2_work_expanded).collect()),
        _ => value.clone(),
    }
}

#[test]
fn native_codec_and_capabilities_stop_bounded_dags_during_live_value_work() {
    a2_work_capability();
    let document = document();
    for operation in ["import", "export", "capabilities"] {
        let source = match operation {
            "import" => "token-import($document, $payload, \"tokens.json\")",
            "export" => "token-export($document, $payload)",
            _ => "value-builder($document, none, $payload)",
        };
        let budget = if operation == "capabilities" {
            64
        } else {
            // A scalar payload is rejected just after document transport work,
            // before canonical printing/codec work. Derive the real prelude fee.
            let (bad, prelude) = a2_work_call(&document, Value::Number(0.0), source, u64::MAX, false);
            assert_eq!(a2_expected_error(bad).code, "R7006");
            prelude + 64
        };
        for depth in [10, 12] {
            for warm in [false, true] {
                crate::editor::clear_cache();
                crate::check::clear_cache();
                if warm {
                    a2_import(&document, a2_token_files(A2_FORMAT)).unwrap();
                }
                let checks = crate::check::CHECKS.with(std::cell::Cell::get);
                let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
                A2_WORK_EVENTS.with(|events| events.borrow_mut().clear());
                let dag = a2_work_dag(depth);
                let payload = match operation {
                    "import" => record(&[("ignored.json", dag)]),
                    "export" => Value::list(vec![dag]),
                    _ => record(&[("op", text("capabilities")), ("path", dag)]),
                };
                let (result, _) = a2_work_call(&document, payload, source, budget, true);
                assert_eq!(a2_expected_error(result).code, "R7201", "{operation}/depth{depth}/warm{warm}");
                let events = A2_WORK_EVENTS.with(|events| events.borrow().clone());
                assert!(
                    events.iter().all(|(cost, _, _)| *cost <= 64),
                    "late bulk charge in {operation}/depth{depth}: {events:?}"
                );
                assert!(
                    events.iter().all(|(_, c, p)| *c == checks && *p == prints),
                    "native phase ran before low-budget traversal stopped: {events:?}"
                );
                assert_eq!(crate::check::CHECKS.with(std::cell::Cell::get), checks);
                assert_eq!(crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get), prints);
            }
        }
    }
    // Strong-owner memoization changes physical walking, never logical fees.
    let source = "token-import($document, $payload, \"tokens.json\")";
    let dag = a2_work_dag(10);
    let (shared, shared_work) =
        a2_work_call(&document, record(&[("ignored.json", dag.clone())]), source, u64::MAX, false);
    let (expanded, expanded_work) =
        a2_work_call(&document, record(&[("ignored.json", a2_work_expanded(&dag))]), source, u64::MAX, false);
    assert_eq!(a2_expected_error(shared).code, "R7006");
    assert_eq!(a2_expected_error(expanded).code, "R7006");
    assert_eq!(shared_work, expanded_work, "a summary must still charge every logical occurrence");
}

#[test]
fn native_codec_and_capabilities_preserve_canonical_native_metadata_text_limits() {
    a2_work_capability();
    use crate::syntax::node::{DeclEntry, Node};
    let long: Rc<str> = "x".repeat(super::super::limits::TEXT_CODE_POINTS + 1).into();
    let nodes = vec![
        Node::Var { name: long.clone() },
        Node::Record { entries: vec![(long.clone(), Value::None)] },
        Node::Lambda { params: vec![long.clone()], body: Value::None },
        Node::Declarations {
            entries: vec![DeclEntry {
                name: "n".into(),
                ty: None,
                value: None,
                key: None,
                range: Some(long.clone()),
            }],
        },
        Node::Declarations {
            entries: vec![DeclEntry {
                name: "n".into(),
                ty: None,
                value: None,
                key: Some(long),
                range: None,
            }],
        },
    ];
    for node in nodes {
        let payload = Value::expr(node);
        let original = document();
        let Value::Record(fields) = original else { panic!("document") };
        let mut fields = (*fields).clone();
        fields.insert("ignored-transport".into(), payload.clone());
        let document = Value::record(fields);
        for source in ["token-import($document, {}, \"tokens.json\")", "token-export($document)"] {
            let (result, _) = a2_work_call(&document, Value::None, source, u64::MAX, false);
            assert_eq!(a2_expected_error(result).code, "R7007", "{source}");
        }
        let request = record(&[("op", text("capabilities")), ("path", payload)]);
        let (result, _) = a2_work_call(
            &super::command::document(),
            request,
            "value-builder($document, none, $payload)",
            u64::MAX,
            false,
        );
        assert_eq!(a2_expected_error(result).code, "R7007");
    }
}

#[test]
fn native_codec_and_capabilities_check_actual_valueless_entry_collections() {
    a2_work_capability();
    use crate::syntax::node::{DeclEntry, Node};
    let entry = DeclEntry { name: "n".into(), ty: None, value: None, key: None, range: None };
    let payload = Value::expr(Node::Declarations {
        entries: vec![entry; super::super::limits::COLLECTION_ENTRIES + 1],
    });
    let original = document();
    let Value::Record(fields) = original else { panic!("document") };
    let mut fields = (*fields).clone();
    fields.insert("ignored-transport".into(), payload.clone());
    for source in ["token-import($document, {}, \"tokens.json\")", "token-export($document)"] {
        let (result, _) = a2_work_call(&Value::record(fields.clone()), Value::None, source, u64::MAX, false);
        assert_eq!(a2_expected_error(result).code, "R7007");
    }
    let request = record(&[("op", text("capabilities")), ("path", payload)]);
    let (result, _) =
        a2_work_call(&document(), request, "value-builder($document, none, $payload)", u64::MAX, false);
    assert_eq!(a2_expected_error(result).code, "R7007");
}

#[test]
fn native_codec_capability_canonical_source_budget_stops_inside_first_real_file() {
    a2_work_capability();
    let document = document();
    for operation in ["import", "export", "capabilities"] {
        let source = match operation {
            "import" => "token-import($document, $payload, \"tokens.json\")",
            "export" => "token-export($document)",
            _ => "value-builder($document, none, $payload)",
        };
        let payload = if operation == "import" {
            a2_token_files(A2_FORMAT)
        } else {
            record(&[("op", text("capabilities"))])
        };
        crate::editor::clear_cache();
        crate::check::clear_cache();
        let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
        A2_WORK_EVENTS.with(|events| events.borrow_mut().clear());
        let (full, _) = a2_work_call(&document, payload.clone(), source, u64::MAX, true);
        assert!(full.is_ok(), "BASE codec/capability prefix: {full:?}");
        let events = A2_WORK_EVENTS.with(|events| events.borrow().clone());
        let first = events.iter().position(|(_, _, p)| *p > prints).expect("canonical source observer");
        // All transport and phase gates are affordable; no canonical output
        // byte is affordable. The real source producer must stop mid-file.
        let budget = events[..first].iter().map(|(cost, _, _)| *cost).sum();
        crate::editor::clear_cache();
        crate::check::clear_cache();
        let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
        let checks = crate::check::CHECKS.with(std::cell::Cell::get);
        A2_WORK_EVENTS.with(|events| events.borrow_mut().clear());
        let (limited, _) = a2_work_call(&document, payload, source, budget, true);
        assert_eq!(a2_expected_error(limited).code, "R7201", "{operation}");
        let events = A2_WORK_EVENTS.with(|events| events.borrow().clone());
        let actual = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
        assert!(
            actual <= prints + 1,
            "packet13 formatted the entire package before its byte fee: {operation}: {events:?}"
        );
        assert_eq!(crate::check::CHECKS.with(std::cell::Cell::get), checks);
        assert!(events.iter().all(|(_, c, _)| *c == checks));
    }
}

#[test]
fn native_codec_internal_canonical_file_does_not_gain_runtime_text_limit() {
    a2_work_capability();
    let original = document();
    let mut written = crate::eval::package_map::written_value(&original).unwrap();
    let line = "x".repeat(super::super::limits::TEXT_CODE_POINTS / 2 + 16);
    assert!(line.chars().count() < super::super::limits::TEXT_CODE_POINTS);
    written.package.pages.get_mut("home").unwrap().file =
        Some(crate::syntax::document::FileNote { head: vec![line.clone(), line], tail: Vec::new() });
    let Value::Record(fields) = original else { panic!("document") };
    let document = crate::eval::package_map::with_package(&fields, &written.package);
    let output = eval(&[("document", document)], "token-export($document)");
    // Two individually valid note texts can make a canonical file longer
    // than a runtime text. ByteWork owns internal files; SourceWork owns
    // generated runtime source strings. The old packet13 used check_text(file).
    assert!(output.is_ok(), "internal file acquired a runtime R7007: {output:?}");
    assert_eq!(field(&output.unwrap(), "diagnostics"), list(vec![]));
}

#[test]
fn native_codec_streamed_canonical_and_raw_utf8_bytes_keep_deterministic_fees() {
    a2_work_capability();
    let document = document();
    let input = r#"{"space":{"$type":"number","$description":"Türkçe","small":{"$value":4}}}"#;
    let text_files = a2_token_files(input);
    let file_files = record(&[(
        "tokens.json",
        Value::File(crate::value::FileRef::new("tokens.json", "application/json", input.as_bytes().to_vec())),
    )]);
    let source = "token-import($document, $payload, \"tokens.json\")";
    let (a, text_cost) = a2_work_call(&document, text_files.clone(), source, u64::MAX, false);
    let (b, file_cost) = a2_work_call(&document, file_files, source, u64::MAX, false);
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(a.unwrap(), b.unwrap());
    // Text transport also pays its existing ValueWork code-point fee. File
    // payload transport is opaque; both pay the same actual UTF-8 byte fee.
    let text_transport = (input.chars().count() as u64).div_ceil(16);
    assert_eq!(text_cost, file_cost + text_transport);
    let (_, warm) = a2_work_call(&document, text_files, source, u64::MAX, false);
    assert_eq!(warm, text_cost);
}

thread_local! {
    static A2_JSON_EVENTS: std::cell::RefCell<Vec<(u64,usize,usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}
fn a2_json_observe(cost: u64) {
    let starts = crate::base::json::JSON_SOURCE_STARTS.with(std::cell::Cell::get);
    let complete = crate::base::json::JSON_SOURCE_COMPLETIONS.with(std::cell::Cell::get);
    A2_JSON_EVENTS.with(|events| events.borrow_mut().push((cost, starts, complete)));
}
fn a2_json_export(document: &Value, budget: u64) -> (EvalResult<Value>, u64) {
    let mut env = FakeEnv::new();
    env.budget = budget;
    env.step_observer = Some(a2_json_observe);
    env.vars.insert("document".into(), document.clone());
    let result = run_in(&mut env, "token-export($document)");
    (result, env.steps)
}
fn a2_json_document() -> Value {
    let files = record(&[
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text(HOME)),
        (
            "variables/space.dsn",
            text(
                "variables space: number\n  mode scheme: light | dark\n  description \"Türkçe metadata\"\n  small\n    light: 4\n    dark: 8\n  alias: var(space.small)\n",
            ),
        ),
    ]);
    field(&eval(&[("files", files)], "parse-package($files)").unwrap(), "document")
}

#[test]
fn native_token_export_runtime_json_budget_stops_before_first_source_completion() {
    a2_work_capability();
    let document = a2_json_document();
    let starts = crate::base::json::JSON_SOURCE_STARTS.with(std::cell::Cell::get);
    A2_JSON_EVENTS.with(|events| events.borrow_mut().clear());
    let (full, _) = a2_json_export(&document, u64::MAX);
    assert!(full.is_ok(), "BASE native export prefix: {full:?}");
    let events = A2_JSON_EVENTS.with(|events| events.borrow().clone());
    let first = events.iter().position(|(_, s, _)| *s > starts).expect("JSON producer phase");
    let budget = events[..first].iter().map(|(fee, _, _)| *fee).sum();
    let starts = crate::base::json::JSON_SOURCE_STARTS.with(std::cell::Cell::get);
    let completions = crate::base::json::JSON_SOURCE_COMPLETIONS.with(std::cell::Cell::get);
    A2_JSON_EVENTS.with(|events| events.borrow_mut().clear());
    let (limited, _) = a2_json_export(&document, budget);
    assert_eq!(a2_expected_error(limited).code, "R7201");
    assert_eq!(crate::base::json::JSON_SOURCE_STARTS.with(std::cell::Cell::get), starts + 1);
    assert_eq!(
        crate::base::json::JSON_SOURCE_COMPLETIONS.with(std::cell::Cell::get),
        completions,
        "packet15's post-hoc JSON text fee let a complete source allocate before refusal"
    );
}

#[test]
fn native_token_export_streamed_format_resolver_and_escape_bytes_match_legacy_producer() {
    a2_work_capability();
    let document = a2_json_document();
    let native = crate::eval::package_map::written_value(&document).unwrap();
    let legacy = crate::tokens::legacy_export::export(&native.package, None).unwrap();
    let (result, _) = a2_json_export(&document, u64::MAX);
    let result = result.unwrap();
    assert_eq!(field(&result, "tokens"), text(&legacy.tokens));
    assert_eq!(field(&result, "resolver"), legacy.resolver.as_deref().map_or(Value::None, text));
    assert_eq!(field(&result, "diagnostics"), list(vec![]));
    // Existing compact and pretty APIs now delegate to the same sink grammar;
    // this exact corpus protects escapes, ordering, Unicode and final newline.
    let json = crate::base::json::Json::Object(vec![
        ("line".into(), crate::base::json::Json::String("Türkçe\n\"\\".into())),
        ("number".into(), crate::base::json::Json::Number(1.25)),
    ]);
    assert_eq!(json.to_pretty_text(), "{\n  \"line\": \"Türkçe\\n\\\"\\\\\",\n  \"number\": 1.25\n}\n");
}

type A2MapEvent = (u64, usize, usize, usize, usize);

thread_local! {
    static A2_MAP_EVENTS: std::cell::RefCell<Vec<A2MapEvent>> = const { std::cell::RefCell::new(Vec::new()) };
}
fn a2_map_observe(cost: u64) {
    use crate::tokens::export::{EXPORT_COPIES, EXPORT_COPY_STARTS, EXPORT_MAP_STARTS, EXPORT_VALUES};
    A2_MAP_EVENTS.with(|events| {
        events.borrow_mut().push((
            cost,
            EXPORT_MAP_STARTS.with(std::cell::Cell::get),
            EXPORT_VALUES.with(std::cell::Cell::get),
            EXPORT_COPY_STARTS.with(std::cell::Cell::get),
            EXPORT_COPIES.with(std::cell::Cell::get),
        ))
    });
}
fn a2_map_export(document: &Value, budget: u64) -> EvalResult<Value> {
    let mut env = FakeEnv::new();
    env.budget = budget;
    env.step_observer = Some(a2_map_observe);
    env.vars.insert("document".into(), document.clone());
    run_in(&mut env, "token-export($document)")
}
#[test]
fn native_token_file_bytes_keep_file_limit_without_a_runtime_text_limit() {
    const A2_NATIVE_FILE_BYTES: usize = 16 << 20;
    a2_work_capability();
    let mut padded = vec![b' '; super::super::limits::TEXT_CODE_POINTS + 1];
    padded.extend_from_slice(A2_FORMAT.as_bytes());
    assert!(padded.len() < A2_NATIVE_FILE_BYTES);
    let input = record(&[(
        "tokens.json",
        Value::File(crate::value::FileRef::new("tokens.json", "application/json", padded.clone())),
    )]);
    let result = a2_import(&document(), input).unwrap();
    assert_eq!(field(&result, "diagnostics"), list(vec![]));
    assert!(!matches!(field(&result, "commands"), Value::List(items) if items.is_empty()));
    // The same bytes transported as a runtime text keep the old Value limit.
    let error =
        a2_expected_error(a2_import(&document(), a2_token_files(std::str::from_utf8(&padded).unwrap())));
    assert_eq!(error.code, "R7007");
    drop(padded);
    let description = "x".repeat(super::super::limits::TEXT_CODE_POINTS + 1);
    let encoded =
        format!(r#"{{"space":{{"$type":"number","$description":"{description}","small":{{"$value":4}}}}}}"#);
    assert!(encoded.len() < A2_NATIVE_FILE_BYTES);
    let oversized_value = record(&[(
        "tokens.json",
        Value::File(crate::value::FileRef::new("tokens.json", "application/json", encoded.into_bytes())),
    )]);
    assert_eq!(
        a2_expected_error(a2_import(&document(), oversized_value)).code,
        "R7007",
        "a formed runtime metadata text still keeps the Value limit"
    );
    drop(description);
    let oversized = vec![b' '; A2_NATIVE_FILE_BYTES + 1];
    let result = a2_import(
        &document(),
        record(&[(
            "tokens.json",
            Value::File(crate::value::FileRef::new("tokens.json", "application/json", oversized)),
        )]),
    )
    .unwrap();
    assert_eq!(field(&result, "commands"), list(vec![]));
    let Value::List(diagnostics) = field(&result, "diagnostics") else { panic!("diagnostics") };
    assert!(diagnostics.iter().any(|d| field(d, "code") == text("D6008")));
}
#[test]
fn native_token_export_mapping_stops_before_value_materialization_after_all_input_fees() {
    a2_work_capability();
    let document = a2_json_document();
    let before = crate::tokens::export::EXPORT_MAP_STARTS.with(std::cell::Cell::get);
    A2_MAP_EVENTS.with(|events| events.borrow_mut().clear());
    assert!(a2_map_export(&document, u64::MAX).is_ok());
    let events = A2_MAP_EVENTS.with(|events| events.borrow().clone());
    let first = events.iter().position(|(_, map, _, _, _)| *map > before).expect("actual mapping stage");
    let budget = events[..first].iter().map(|e| e.0).sum();
    let values = crate::tokens::export::EXPORT_VALUES.with(std::cell::Cell::get);
    let result = a2_map_export(&document, budget);
    assert_eq!(a2_expected_error(result).code, "R7201");
    assert_eq!(
        crate::tokens::export::EXPORT_VALUES.with(std::cell::Cell::get),
        values,
        "uncorrected16 built every mapped Json before consulting its first output sink"
    );
}
#[test]
fn native_token_export_resolver_copy_debt_is_paid_before_full_tree_clone() {
    a2_work_capability();
    let document = a2_json_document();
    let before = crate::tokens::export::EXPORT_COPY_STARTS.with(std::cell::Cell::get);
    A2_MAP_EVENTS.with(|events| events.borrow_mut().clear());
    assert!(a2_map_export(&document, u64::MAX).is_ok());
    let events = A2_MAP_EVENTS.with(|events| events.borrow().clone());
    let first =
        events.iter().position(|(_, _, _, copies, _)| *copies > before).expect("actual resolver copy");
    let budget = events[..first].iter().map(|e| e.0).sum();
    let copies = crate::tokens::export::EXPORT_COPIES.with(std::cell::Cell::get);
    assert_eq!(a2_expected_error(a2_map_export(&document, budget)).code, "R7201");
    assert_eq!(
        crate::tokens::export::EXPORT_COPIES.with(std::cell::Cell::get),
        copies,
        "the real borrowed tree must be charged before a complete Resolver clone"
    );
}
