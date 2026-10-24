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
    for op in ["duplicate", "add-asset", "fix", "undo", "redo"] {
        let command = format!("{{ op: {op}, target: \"{FRAME}\" }}");
        let (refusal, _) = refused(&start, &command, None);
        assert_eq!(refusal, format!("The command `{op}` is not implemented by this engine build."));
    }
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
