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
