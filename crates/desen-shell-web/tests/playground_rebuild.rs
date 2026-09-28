//! MVP 1 criterion (a) at the command level: a brand-new project rebuilt
//! into the playground's own package K, one UI act at a time.
//!
//! The script is generated from K (`script`), replayed in the playground's
//! state through `run-command` (`oracle`), and the result must be K byte for
//! byte, notes aside (`notes`): no command writes a note (08 §8.3). The
//! coverage guard names every node of K that no act of the UI builds, so a
//! construct the UI cannot make turns these tests red. Set
//! `DESEN_REBUILD_SCRIPT=<path>` to write the script as a checklist a human
//! can follow.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

#[path = "playground_scenario/mod.rs"]
mod playground_scenario;

#[path = "playground_rebuild/notes.rs"]
mod notes;
#[path = "playground_rebuild/oracle.rs"]
mod oracle;
#[path = "playground_rebuild/script.rs"]
mod script;
#[path = "playground_rebuild/ui.rs"]
mod ui;

use std::rc::Rc;
use std::sync::OnceLock;

use desen_core::editor::{Command, Editor, LineRef, ThingRef};
use desen_core::schema::{self, Class};
use desen_core::syntax::document::Content;
use oracle::Files;
use script::{AnswerKey, Mistake, Step};
use ui::{Outcome, Ui};

/// K: the playground package's files, as `archive_folder` reads them
/// (hidden files skipped).
fn answer_key() -> Vec<(String, Content)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen");
    let archive = desen_core::base::archive::archive_folder(&dir).unwrap();
    archive
        .entries()
        .iter()
        .map(|e| (e.path.clone(), Content::from_bytes(&e.path, e.bytes.clone())))
        .collect()
}

fn text(t: &str) -> Content {
    Content::Text(Rc::from(t))
}

/// The script, or the nodes of K no act builds.
type Script = Result<Vec<Step>, Vec<String>>;

/// The script S, generated once for the tests of this file, and how long
/// that took.
fn script() -> &'static (Script, std::time::Duration) {
    static SCRIPT: OnceLock<(Script, std::time::Duration)> = OnceLock::new();
    SCRIPT.get_or_init(|| {
        let started = std::time::Instant::now();
        let script = script::generate(&AnswerKey::new(answer_key()));
        (script, started.elapsed())
    })
}

/// S replayed from the editor at launch, once for the tests of this file,
/// and how long the replay took.
fn replayed() -> &'static (oracle::Replay, std::time::Duration) {
    static REPLAY: OnceLock<(oracle::Replay, std::time::Duration)> = OnceLock::new();
    REPLAY.get_or_init(|| {
        let steps = steps();
        let started = std::time::Instant::now();
        let replay = oracle::replay(answer_key(), steps);
        (replay, started.elapsed())
    })
}

fn steps() -> &'static [Step] {
    match &script().0 {
        Ok(steps) => steps,
        Err(uncovered) => panic!("no act builds these nodes of K:\n{}", uncovered.join("\n")),
    }
}

/// P1–P3: K is canonical (as `roundtrip.rs::playground_is_canonical` also
/// holds), `desen check` finds nothing in it, and each thing's lines of a
/// shorthand group are already their minimal cover (08 §8.10 item 4): the
/// editor, writing any of them again, writes the thing's lines as they are.
#[test]
fn the_answer_key_is_canonical_checked_and_minimally_covered() {
    let files = answer_key();
    let bytes: Vec<(String, Vec<u8>)> = files.iter().map(|(p, c)| (p.clone(), c.bytes().to_vec())).collect();
    let (package, diagnostics) = desen_core::check::check_files(&bytes);
    assert!(diagnostics.is_empty(), "P2: `desen check` finds nothing: {diagnostics:#?}");
    let package = package.unwrap();
    let printed = desen_core::syntax::format_package(&package);
    let dsn: Vec<&(String, Vec<u8>)> = bytes.iter().filter(|(p, _)| p.ends_with(".dsn")).collect();
    assert_eq!(printed.len(), dsn.len(), "P1: every .dsn file is printed");
    for ((path, text), (source_path, source)) in printed.iter().zip(dsn) {
        assert_eq!(path, source_path);
        assert!(text.as_bytes() == source.as_slice(), "P1: {path} is canonical");
    }

    // The keys the minimal cover rewrites: a shorthand group's, its aliases'
    // and its leaves'.
    let mut covered: Vec<&str> = Vec::new();
    for g in schema::entries() {
        if g.class == Class::Group && g.shorthand.is_some() && g.composite.is_empty() {
            covered.push(g.path);
            covered.extend(g.covers);
            covered.extend(
                schema::entries()
                    .iter()
                    .filter(|a| a.class == Class::Alias && a.parent() == Some(g.path))
                    .map(|a| a.path),
            );
        }
    }
    let editor = Editor::new(&package);
    let mut failures = Vec::new();
    for (file, tree) in package
        .screens
        .iter()
        .map(|(n, t)| (format!("screens/{n}.dsn"), t))
        .chain(package.templates.iter().map(|(n, t)| (format!("templates/{n}.dsn"), t)))
    {
        for (id, _, thing) in ui::things(tree, &file) {
            let at = ThingRef::from_identity(&id).unwrap();
            for (key, member) in thing.properties.iter().filter(|(k, _)| covered.contains(&k.as_str())) {
                let line = LineRef::new(&at, key);
                let again = editor.apply(&Command::Set(line, member.value.clone())).unwrap();
                let page = if file.starts_with("screens/") {
                    &again.document().screens
                } else {
                    &again.document().templates
                };
                let tree = &page[&at.page.name];
                let (_, _, rewritten) =
                    ui::things(tree, &file).into_iter().find(|(i, _, _)| *i == id).unwrap();
                let keys = |t: &desen_core::syntax::document::Thing| -> Vec<String> {
                    t.properties.iter().map(|(k, m)| format!("{k}: {:?}", m.value)).collect()
                };
                if keys(rewritten) != keys(thing) {
                    failures.push(format!("{id} (writing {key})"));
                }
            }
        }
    }
    failures.dedup();
    assert!(
        failures.is_empty(),
        "P3: these things' lines are not their minimal cover:\n{}",
        failures.join("\n")
    );
}

/// Every node of K maps to an act: the coverage guard names none, and the
/// generator gives every thing, argument and line its acts.
#[test]
fn every_node_of_the_answer_key_has_a_step() {
    let key = AnswerKey::new(answer_key());
    let uncovered = script::uncovered(&key);
    assert!(uncovered.is_empty(), "no act builds:\n{}", uncovered.join("\n"));
    assert!(!steps().is_empty());
}

/// The guard's self-test: a package with a construct no act of the UI
/// builds, a collection of variables, is not given a script; the guard
/// names the collection and nothing else.
#[test]
fn the_coverage_guard_names_a_construct_with_no_step() {
    let files = vec![
        (
            "package.dsn".to_string(),
            text("desen 1\n\npackage desen/probe\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n"),
        ),
        ("screens/home.dsn".to_string(), text("thing home\n  appearance.fill.color: var(color.primary)\n")),
        ("variables/color.dsn".to_string(), text("variables color: color\n  primary: #0D99FF\n")),
    ];
    let key = AnswerKey::new(files.clone());
    assert!(key.folder.diagnostics.is_empty(), "{:#?}", key.folder.diagnostics);
    assert_eq!(script::uncovered(&key), ["variables/color.dsn#color"]);
    assert_eq!(script::generate(&key).err().unwrap(), ["variables/color.dsn#color"]);
    // Without it, the same package has a script.
    let without = vec![
        files[0].clone(),
        ("screens/home.dsn".to_string(), text("thing home\n  appearance.fill.color: #0D99FF\n")),
    ];
    assert!(script::generate(&AnswerKey::new(without)).is_ok());
}

/// C1': the script, replayed through `run-command` from a new project,
/// writes K byte for byte, notes aside.
#[test]
fn the_script_rebuilds_the_playground_through_run_command() {
    let steps = steps();
    if let Ok(path) = std::env::var("DESEN_REBUILD_SCRIPT") {
        std::fs::write(&path, script::checklist(steps)).unwrap();
    }
    let (replayed, took) = replayed();
    let (expected, stripped) = oracle::expected(answer_key());
    println!(
        "{} steps, generated in {:.2} s and replayed through run-command in {:.2} s",
        steps.len(),
        script().1.as_secs_f64(),
        took.as_secs_f64()
    );
    println!(
        "{} notes stripped, in {} comment lines:",
        stripped.len(),
        stripped.iter().map(|s| s.lines).sum::<usize>()
    );
    for note in &stripped {
        println!("  {} ({} lines)", note.node, note.lines);
    }
    assert!(
        replayed.failures.is_empty(),
        "acts that did not do what the script says:\n{}",
        replayed.failures.join("\n")
    );
    assert_same(&replayed.files, &expected);
}

fn assert_same(actual: &Files, expected: &Files) {
    let paths = |f: &Files| f.keys().cloned().collect::<Vec<_>>();
    assert_eq!(paths(actual), paths(expected), "the same set of files");
    for (path, bytes) in expected {
        let got = &actual[path];
        if got != bytes {
            let (got, want) = (String::from_utf8_lossy(got), String::from_utf8_lossy(bytes));
            let line = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(0);
            panic!(
                "{path} differs at line {}:\n  rebuilt: {:?}\n  K:       {:?}",
                line + 1,
                got.lines().nth(line),
                want.lines().nth(line)
            );
        }
    }
}

/// The script's three mistakes are refused and change nothing: a parse
/// error and a type error under the row, where `check-value` reads the
/// text, and a name nothing declares, which `run-command` refuses.
#[test]
fn the_scripts_mistakes_are_refused_and_change_nothing() {
    let steps = steps();
    let (replayed, _) = replayed();
    let kinds: Vec<Mistake> = replayed.mistakes.iter().map(|m| m.mistake).collect();
    assert_eq!(kinds, [Mistake::Parse, Mistake::Type, Mistake::Unknown]);
    for m in &replayed.mistakes {
        assert!(m.unchanged, "step {}: {:?} changed the editor's state", m.step, m.mistake);
        let refused_by_row = matches!(m.outcome, Outcome::Error(_));
        let refused_by_command = matches!(m.outcome, Outcome::Refused(_));
        match m.mistake {
            Mistake::Parse | Mistake::Type => assert!(refused_by_row, "step {}: {:?}", m.step, m.outcome),
            Mistake::Unknown => assert!(refused_by_command, "step {}: {:?}", m.step, m.outcome),
        }
        // Its line's own act follows it.
        let next = steps.iter().skip(m.step).find(|s| s.mistake.is_none()).unwrap();
        let (script::Act::Set { key, .. }, script::Act::Set { key: mistaken, .. }) =
            (&next.act, &steps[m.step - 1].act)
        else {
            panic!("a mistake is a line row's commit");
        };
        assert_eq!(key, mistaken);
    }
}

/// The acts are the playground's own: the rows the script writes through
/// are the rows the running playground shows, for its entry screen's root
/// and for an instance on that page.
#[test]
fn the_scripts_rows_are_the_running_playgrounds() {
    use playground_scenario::{Session, key};
    let files = answer_key();
    let mut session = Session::start();
    let mut model = Ui::launch(files);
    let package = model.package();
    let things = model.layers(&package);
    let instance = things.iter().find(|id| {
        let tree = ui::tree_of(&package, id.split_once('#').unwrap().0).unwrap();
        ui::things(tree, id.split_once('#').unwrap().0)
            .iter()
            .any(|(i, _, t)| i == *id && t.property("structure.instance").is_some())
    });
    for thing in std::iter::once(&things[0]).chain(instance) {
        let row = session.layer_row(thing);
        session.select_row(row);
        assert_eq!(model.select(thing), Outcome::Done);
        let shown: Vec<String> = session
            .find_all(|i| i.contains("/properties-panel/row[") && i.ends_with(']'))
            .into_iter()
            .map(|t| {
                let identity = session.engine.identity(t).unwrap().to_string();
                identity[identity.rfind("/properties-panel/row").unwrap() + "/properties-panel/row".len()..]
                    .to_string()
            })
            .collect();
        let rows: Vec<String> = model.rows(&model.package()).iter().map(|r| key(&r.id)).collect();
        assert_eq!(shown, rows, "the rows of {thing}");
    }
}
