//! Desen App version 1 criterion (a) at the command level: a brand-new project rebuilt
//! into the unpublished draft of the playground's own package K, one UI act at a time.
//!
//! The script is generated from K (`script`), replayed in the playground's
//! state through `run-command` (`oracle`), and the result must be K byte for
//! byte, notes aside (`notes`): no command writes a note (08 §8.3). Only
//! the tool-owned publication version becomes New project's `0.0.0`;
//! required engine, identity and every design file stay exact. The
//! coverage guard names every node of K that no act of the UI builds, so a
//! construct the UI cannot make turns these tests red. Set
//! `DESEN_REBUILD_SCRIPT=<path>` to write the script as a checklist a human
//! can follow.
//!
//! The same script is then played through the running playground's own UI
//! (`driver`): presses, wheels and typing in, the protocol's tick output
//! out, and the document it leaves must be K too (`compare`). The package
//! X it leaves browses like K (B1) and, launched, rebuilds itself (B2):
//! X2 = X, with the same tick outputs as the build on K.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

#[path = "playground_scenario/mod.rs"]
mod playground_scenario;

#[path = "playground_rebuild/compare.rs"]
mod compare;
#[path = "playground_rebuild/driver.rs"]
mod driver;
#[path = "playground_rebuild/layers.rs"]
mod layers;
#[path = "playground_rebuild/notes.rs"]
mod notes;
#[path = "playground_rebuild/oracle.rs"]
mod oracle;
#[path = "playground_rebuild/script.rs"]
mod script;
#[path = "playground_rebuild/short_run.rs"]
mod short_run;
#[path = "playground_rebuild/ui.rs"]
mod ui;

#[path = "support/png.rs"]
mod png;

use std::rc::Rc;
use std::sync::OnceLock;

use desen_core::editor::{Command, Editor, LineRef, ThingRef};
use desen_core::schema::{self, Class};
use desen_core::syntax::document::Content;
use oracle::Files;
use script::{AnswerKey, Mistake, Step};
use ui::{Outcome, Ui};

/// The saved package's exact files, as `archive_folder` reads them.
fn saved_key() -> Vec<(String, Content)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../project/desen.package");
    let archive = desen_core::base::archive::archive_folder(&dir).unwrap();
    archive
        .entries()
        .iter()
        .map(|e| (e.path.clone(), Content::from_bytes(&e.path, e.bytes.clone())))
        .collect()
}

/// K is a new draft: publication writes `version` (08 §8.3 item 3),
/// while the UI's New project starts at `0.0.0` (08 §8.11 item 3).
/// Publication receipts are checked separately by app_web::publication.
fn answer_key() -> Vec<(String, Content)> {
    let mut files = saved_key();
    let mut folder = desen_core::syntax::read_folder(files.clone(), &[]);
    let (_, version) = folder.package.manifest.options.iter_mut().find(|(key, _)| key == "version").unwrap();
    version.value = desen_core::value::Value::text("0.0.0");
    let (_, manifest) = desen_core::syntax::format_package(&folder.package)
        .into_iter()
        .find(|(path, _)| path == "package.dsn")
        .unwrap();
    let (_, content) = files.iter_mut().find(|(path, _)| path == "package.dsn").unwrap();
    *content = text(&manifest);
    files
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
/// editor, writing any of them again with K's notes stripped, as the
/// rebuild writes them, writes the thing's lines as they are.
#[test]
fn the_answer_key_is_canonical_checked_and_minimally_covered() {
    let files = saved_key();
    let bytes: Vec<(String, Vec<u8>)> = files.iter().map(|(p, c)| (p.clone(), c.bytes().to_vec())).collect();
    let (package, diagnostics) = desen_core::check::check_files(&bytes);
    assert!(diagnostics.is_empty(), "P2: `desen check` finds nothing: {diagnostics:#?}");
    let mut package = package.unwrap();
    let draft = answer_key();
    for ((saved_path, saved), (draft_path, drafted)) in files.iter().zip(&draft) {
        assert_eq!(saved_path, draft_path);
        if saved_path != "package.dsn" {
            assert_eq!(saved.bytes(), drafted.bytes(), "every design file stays byte exact");
        }
    }
    let mut draft_manifest = desen_core::syntax::read_folder(draft, &[]).package.manifest;
    let (_, draft_version) = draft_manifest.options.iter_mut().find(|(key, _)| key == "version").unwrap();
    assert_eq!(draft_version.value, desen_core::value::Value::text("0.0.0"));
    draft_version.value =
        package.manifest.options.iter().find(|(key, _)| key == "version").unwrap().1.value.clone();
    assert_eq!(draft_manifest, package.manifest, "only the publication version changes");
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
    // A line with a note keeps its group as written (08 §8.10 item 4); the
    // rebuild writes no notes.
    notes::strip_notes(&mut package);
    let editor = Editor::new(&package);
    let mut failures = Vec::new();
    for (file, tree) in package.source_trees() {
        for (id, _, thing) in ui::things(tree, &file) {
            let at = ThingRef::from_identity(&id).unwrap();
            for (key, member) in thing.properties.iter().filter(|(k, _)| covered.contains(&k.as_str())) {
                let line = LineRef::new(&at, key);
                let again = editor.apply(&Command::Set(line, member.value.clone())).unwrap();
                let (_, _, rewritten) =
                    ui::page_things(again.document(), &file).into_iter().find(|(i, _, _)| *i == id).unwrap();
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

/// B2's trace preserves correspondence between every real backend project,
/// including projects created by the running UI after the seeded one.
#[test]
fn the_cloud_trace_tracks_projects_created_after_the_seed() {
    use desen_core::base::json::{self, Json};
    use desen_frame::{Header, HttpBody, HttpMethod, HttpRequest, ResponsePart};
    use playground_scenario::cloud::{Cloud, ORIGIN};

    fn replay() -> String {
        let files = Files::from([("package.dsn".into(), PACKAGE.as_bytes().to_vec())]);
        let mut cloud = Cloud::new();
        let seeded = cloud.seed(&archive_of(&files), "Seeded");
        let mut projects = vec![seeded.clone()];
        let mut bodies = Vec::new();
        for (index, name) in ["Created A", "Created B"].into_iter().enumerate() {
            let body = Json::Object(vec![
                ("name".into(), Json::String(name.into())),
                ("files".into(), desen_app_server::encode_files(&files)),
            ]);
            let request = HttpRequest {
                id: index as u64 + 1,
                method: HttpMethod::Post,
                url: format!("{ORIGIN}/app/v1/projects"),
                headers: vec![Header { name: "Content-Type".into(), value: "application/json".into() }],
                body: Some(HttpBody::Bytes(body.to_text().into_bytes())),
                credentials: Vec::new(),
                cookies: true,
                stream: None,
                timeout: 30_000,
            };
            let responses = cloud.respond(&request);
            assert!(matches!(responses[0].part, ResponsePart::Head { status: 201, .. }));
            let ResponsePart::Chunk { bytes } = &responses[1].part else { panic!("the real API body") };
            projects.push(json::parse_bytes(bytes).unwrap());
            bodies.push(bytes.clone());
        }
        let ids = projects
            .iter()
            .map(|project| match project.get("id") {
                Some(Json::String(id)) => id.clone(),
                _ => panic!("the backend's project ID"),
            })
            .collect::<Vec<_>>();
        assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
        assert_eq!(cloud.project, Some(seeded), "response tracking does not replace the seeded project");
        let reply = cloud.api("GET", &format!("/app/v1/projects/{}/history", ids[1]), Json::Null);
        assert_eq!(reply.status, 200);
        let history = json::parse_bytes(&reply.body).unwrap();
        let trace = format!(
            "{:?} {projects:?} {history:?} url {ORIGIN}/app/v1/projects/{} node projects[{}] input7 t16 due500 unknown-id",
            cloud.account, ids[1], ids[1]
        );
        let normalized = cloud.canonical_debug(&trace);
        for id in &ids {
            assert!(!normalized.contains(id), "every observed project ID is normalized");
        }
        for index in 0..ids.len() {
            assert!(normalized.contains(&format!("<fixture-project-id-{}>", index + 1)));
        }
        assert!(normalized.contains("url https://app.fixture.test/app/v1/projects/<fixture-project-id-2> node projects[<fixture-project-id-2>]"));
        assert!(normalized.contains("input7 t16 due500 unknown-id"));
        let Json::Array(revisions) = &history else { panic!("the real history") };
        let Some(Json::String(revision)) = revisions[0].get("id") else { panic!("the durable revision") };
        assert!(normalized.contains(revision), "revision identities are kept exact");
        for project in &projects {
            let Some(Json::Number(time)) = project.get("time_ms") else { panic!("the server time") };
            let engine_values = format!("t: {time:?}, due: {time:?}, value: {time:?}");
            assert_eq!(cloud.canonical_debug(&engine_values), engine_values);
        }
        for (body, id) in bodies.iter().zip(&ids[1..]) {
            assert!(String::from_utf8_lossy(body).contains(id), "API response bytes retain the real ID");
        }
        normalized
    }

    assert_eq!(replay(), replay(), "two real backend sessions have the same engine trace");
}

const PACKAGE: &str =
    "desen 1\n\npackage acme/probe\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

fn package(files: &[(&str, &str)]) -> Vec<(String, Content)> {
    files.iter().map(|(path, t)| (path.to_string(), text(t))).collect()
}

/// The guard's self-test: constructs no act of the UI builds are named and
/// get no script. A collection of variables and a file that is no package
/// file have no act at all; on a thing,
/// an argument of a thing that is no instance has no row, a key the schema
/// does not know has no row, and a value `check-value` refuses cannot be
/// entered in its row. The same package without them has a script.
#[test]
fn the_coverage_guard_names_a_construct_with_no_step() {
    let files = package(&[
        ("package.dsn", PACKAGE),
        (
            "pages/home.dsn",
            "page home\n\nthing home\n  structure.screen: true\n  label: \"x\"\n  appearance.fill.color: var(color.primary)\n  content.text.value: 12\n  unknown.key: 1\n",
        ),
        ("variables/color.dsn", "variables color: color\n  primary: #0D99FF\n"),
        ("README.txt", "Not a package file."),
    ]);
    let key = AnswerKey::new(files);
    let uncovered = script::uncovered(&key);
    let named = [
        "variables/color.dsn#color",
        "README.txt: ",
        "pages/home.dsn#home@label: no argument row",
        "pages/home.dsn#home@content.text.value: `check-value` refuses `12`",
        "pages/home.dsn#home@unknown.key: no row",
    ];
    assert_eq!(uncovered.len(), named.len(), "{uncovered:#?}");
    for (found, expected) in uncovered.iter().zip(named) {
        assert!(found.starts_with(expected), "{found} names {expected}");
    }
    assert_eq!(script::generate(&key).err().unwrap(), uncovered);
    let without = package(&[
        ("package.dsn", PACKAGE),
        (
            "pages/home.dsn",
            "page home\n\nthing home\n  structure.screen: true\n  appearance.fill.color: #0D99FF\n",
        ),
    ]);
    assert!(script::generate(&AnswerKey::new(without)).is_ok());
}

/// The generator reads no fact of today's K: packages with other
/// constructs the UI builds are rebuilt byte for byte too. One has a
/// template with a `desen::Rect` parameter and a list-form
/// `structure.example`, things and pages named as the engine names new
/// ones, a second screen and a comment; in the other, two templates make
/// instances of each other.
#[test]
fn other_packages_are_rebuilt_too() {
    let others = [
        package(&[
            ("package.dsn", PACKAGE),
            (
                "pages/work.dsn",
                "page work\n  placements: { home: { x: -12, y: 25 }, sketch: { x: 220, y: 0 } }\n\nthing home\n  structure.screen: true\n\nthing sketch\n  content.text.value: \"Independent\"\n",
            ),
            ("pages/empty.dsn", "page empty\n"),
            ("templates/card.dsn", "thing card\n  structure.template: true\n"),
        ]),
        package(&[
            ("package.dsn", "desen 1\n\npackage acme/probe\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"),
            ("pages/blank.dsn", "page blank\n"),
        ]),
        package(&[
            ("package.dsn", PACKAGE),
            (
                "pages/home.dsn",
                "page home\n\nthing home\n  structure.screen: true\n  layout.flow: vertical\n\n  thing thing-2\n\n  // a note\n  thing thing-1\n    content.text.value: \"x\"\n\n  thing card\n    box: rect(1, 2, 3, 4)\n    title: \"Hi\"\n    structure.instance: card\n",
            ),
            ("pages/screen-1.dsn", "page screen-1\n\nthing screen-1\n  structure.screen: true\n"),
            (
                "templates/card.dsn",
                "thing card\n  content.text.value: $title\n  structure.template: true\n  structure.parameters: { $box: desen::Rect, $title: text }\n  structure.example: [\n    { name: main, arguments: { box: rect(0, 0, 10, 10), title: \"A\" } },\n    { name: other, arguments: { box: rect(0, 0, 20, 20), title: \"B\" } },\n  ]\n",
            ),
            ("templates/template-1.dsn", "thing template-1\n  structure.template: true\n"),
        ]),
        package(&[
            ("package.dsn", PACKAGE),
            (
                "pages/home.dsn",
                "page home\n\nthing home\n  structure.screen: true\n\n  thing p\n    items: []\n    structure.instance: ping\n",
            ),
            (
                "templates/ping.dsn",
                "thing ping\n  structure.template: true\n  structure.parameters: { $items: list<number> }\n\n  thing child\n    items: $items\n    structure.each: $items as $i\n    structure.instance: pong\n",
            ),
            (
                "templates/pong.dsn",
                "thing pong\n  structure.template: true\n  structure.parameters: { $items: list<number> }\n\n  thing child\n    items: $items\n    structure.each: $items as $i\n    structure.instance: ping\n",
            ),
        ]),
    ];
    for files in others {
        let bytes: Vec<(String, Vec<u8>)> =
            files.iter().map(|(p, c)| (p.clone(), c.bytes().to_vec())).collect();
        let (_, diagnostics) = desen_core::check::check_files(&bytes);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let steps = script::generate(&AnswerKey::new(files.clone())).unwrap();
        let replayed = oracle::replay(files.clone(), &steps);
        assert!(replayed.failures.is_empty(), "{:#?}", replayed.failures);
        assert_same(&replayed.files, &oracle::expected(files).0);
    }
}

/// Contract declaration controls reconstruct types, fields, member parameters,
/// result types and options through real commands. The created samples are
/// part of the answer key and the byte comparison, not ignored by the proof.
#[test]
fn declaration_controls_rebuild_contract_and_type_files() {
    let files = package(&[
        ("package.dsn", "desen 1\n\npackage acme/contracts\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"),
        ("pages/blank.dsn", "page blank\n"),
        ("types.dsn", "type Config\n  enabled: boolean\n"),
        (
            "contract.dsn",
            "type Receipt\n  id: text\n\ntype Results = list<Receipt>\n\ndata receipts(limit: number?): Results\n\naction submit(items: list<Receipt>): Receipt\n  errors: [invalid-design]\n",
        ),
        ("samples/receipts.dsn", "sample receipts\n"),
        ("samples/submit.dsn", "sample submit\n"),
    ]);
    let steps = script::generate(&AnswerKey::new(files.clone())).unwrap();
    assert!(
        steps.iter().any(
            |s| matches!(&s.act, script::Act::CreateDeclaration { kind, .. } if kind == "action-member")
        )
    );
    assert!(steps.iter().any(
        |s| matches!(&s.act, script::Act::SetDeclaration { target, .. } if target.ends_with("/param:items"))
    ));
    let replayed = oracle::replay(files.clone(), &steps);
    assert!(replayed.failures.is_empty(), "{:#?}", replayed.failures);
    assert_same(&replayed.files, &oracle::expected(files).0);
}

/// The visible declaration controls, including their staged Apply action,
/// run through pointer and keyboard protocol events rather than test commands.
#[test]
fn declaration_controls_play_through_the_ui() {
    use script::Act;
    let acts = [
        Act::NewProject { identity: "acme/contracts".into() },
        Act::CreateDeclaration { kind: "contract-type".into(), name: "Receipt".into(), result: None },
        Act::SetDeclaration { target: "contract.dsn#type:Receipt/field:id".into(), text: "text".into() },
        Act::CreateDeclaration {
            kind: "action-member".into(),
            name: "submit".into(),
            result: Some("Receipt".into()),
        },
        Act::SetDeclaration {
            target: "contract.dsn#action:submit/param:payload".into(),
            text: "text".into(),
        },
        Act::SetDeclaration {
            target: "contract.dsn#action:submit/option:errors".into(),
            text: "[invalid-design]".into(),
        },
        Act::ApplyDeclarations,
    ];
    let mut driver = driver::Driver::launch(playground_scenario::archive());
    for act in acts {
        let step = Step { act, mistake: None };
        driver.perform(&step).unwrap_or_else(|why| panic!("{}: {why}", step.act.describe()));
    }
    let expected = package(&[
        ("package.dsn", "desen 1\n\npackage acme/contracts\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"),
        ("pages/page-1.dsn", "page page-1\n"),
        (
            "contract.dsn",
            "type Receipt\n  id: text\n\naction submit(payload: text): Receipt\n  errors: [invalid-design]\n",
        ),
        ("samples/submit.dsn", "sample submit\n"),
    ]);
    assert_same(&oracle::format_package(&driver.document()), &oracle::expected(expected).0);
}

#[test]
fn authored_sample_options_remain_outside_declaration_controls() {
    let files = package(&[
        ("package.dsn", "desen 1\n\npackage acme/contracts\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"),
        ("pages/blank.dsn", "page blank\n"),
        ("contract.dsn", "action submit(): text\n"),
        ("samples/submit.dsn", "sample submit\n  result: \"ok\"\n"),
    ]);
    assert_eq!(script::uncovered(&AnswerKey::new(files)), ["samples/submit.dsn#submit"]);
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
    if let Err(why) = compare::same(actual, expected) {
        panic!("{why}");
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
        let script::Act::Set { text: mistaken_text, .. } = &steps[m.step - 1].act else {
            panic!("a mistake is a line row's commit");
        };
        match (&m.mistake, &m.outcome) {
            // The row reads the text and runs no command.
            (Mistake::Parse | Mistake::Type, Outcome::Error(_)) => assert_eq!(m.commands, 0),
            // The command runs and is refused for the name it reads.
            (Mistake::Unknown, Outcome::Refused(why)) => {
                assert_eq!(m.commands, 1);
                assert!(why.contains(mistaken_text.as_str()), "step {}: {why}", m.step);
            }
            _ => panic!("step {}: {:?} gave {:?}", m.step, m.mistake, m.outcome),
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
/// are the rows the running playground shows, for its editor definition's root,
/// for an instance in that definition, and with a pending row a key row asked
/// for.
#[test]
fn the_scripts_rows_are_the_running_playgrounds() {
    use playground_scenario::{EDITOR_ROOT, Session, key};
    let mut session = Session::start();
    let mut model = Ui::launch(answer_key());
    assert!(matches!(model.open_page("templates/editor-workspace.dsn"), Outcome::Done | Outcome::Unchanged));
    let package = model.package();
    let things = model.layers(&package);
    let root = things[0].clone();
    let file = root.split_once('#').unwrap().0.to_string();
    let tree = ui::tree_of(&package, &file).unwrap();
    let instance = ui::things(tree, &file)
        .into_iter()
        .find(|(_, _, t)| t.property("structure.instance").is_some())
        .map(|(id, _, _)| id)
        .expect("the editor definition has an instance");
    let shown = |session: &Session| -> Vec<String> {
        session
            .find_all(|i| {
                i.starts_with(&format!("{EDITOR_ROOT}/.properties-panel/.group["))
                    && i.contains("/.row[")
                    && i.ends_with(']')
            })
            .into_iter()
            .map(|t| {
                let identity = session.engine.identity(t).unwrap().to_string();
                let at = identity.rfind("/.row").unwrap() + "/.row".len();
                identity[at..].to_string()
            })
            .collect()
    };
    let rows =
        |model: &Ui| -> Vec<String> { model.rows(&model.package()).iter().map(|r| key(&r.id)).collect() };
    for thing in [&root, &instance] {
        let row = session.layer_row(thing);
        session.select_row(row);
        session.open_all_groups();
        assert_eq!(model.select(thing), Outcome::Done);
        assert_eq!(shown(&session), rows(&model), "the rows of {thing}");
    }
    // A key row's commit asks for a pending row, in both.
    let slot = ui::slots().into_iter().find(|s| s.is_key && s.form.starts_with('.')).unwrap();
    let part = ".rebuilt";
    assert_eq!(model.key(&slot.key, &slot.form, part), Outcome::Done);
    commit(&mut session, &slot.id, part);
    assert_eq!(shown(&session), rows(&model), "the rows with a pending row");
}

/// Replaces the text of a Properties row and commits it with Enter.
fn commit(session: &mut playground_scenario::Session, row: &str, text: &str) {
    use desen_frame::{InputKind, KeyInput, KeyPhase, Modifiers, TextEvent};
    let field = session.row_field(row);
    let (x, y) = session.center(field);
    session.click(x, y);
    assert_eq!(session.engine.focused(), Some(field), "the field has focus");
    let key = |session: &mut playground_scenario::Session, name: &str, modifiers: Modifiers| {
        for kind in [KeyPhase::Down, KeyPhase::Up] {
            session.input(InputKind::Key(KeyInput {
                kind,
                key: name.into(),
                physical: name.into(),
                text: None,
                repeat: false,
                modifiers,
                clipboard: None,
            }));
        }
    };
    // Select all: a ctrl chord in the default environment (schema/03 I3).
    key(session, "a", Modifiers { ctrl: true, ..Modifiers::default() });
    session.input(InputKind::Text(TextEvent::Insert { text: text.into() }));
    key(session, "Enter", Modifiers::default());
    session.tick();
    session.tick();
}

/// The human short run, cut from S once for the tests of this file.
fn short() -> &'static short_run::ShortRun {
    static SHORT: OnceLock<short_run::ShortRun> = OnceLock::new();
    SHORT.get_or_init(|| short_run::cut(steps(), answer_key()))
}

const HUMAN_RUN: &str = "app/docs/human-run.md";
const OPEN: &str = "<!-- short-run: generated, do not edit -->\n";
const CLOSE: &str = "<!-- /short-run -->\n";

/// The short run is cut from S and does what the checklist says, from the
/// editor at launch: every step is done; `tool-button.dsn` is K's, notes
/// aside; each thing of the toolbar has K's lines but the ones left out;
/// and the checklist in app/docs/human-run.md is this run's. Set
/// `DESEN_WRITE_HUMAN_RUN=1` to write the checklist there.
#[test]
fn the_human_short_run_is_cut_from_the_script() {
    let run = short();
    let mut ui = Ui::launch(answer_key());
    for (i, step) in run.steps.iter().enumerate() {
        let outcome = step.act.perform(&mut ui);
        assert_eq!(outcome, Outcome::Done, "step {}. {}", i + 1, step.act.describe());
    }
    assert_eq!(run.steps.len(), 78, "the two control templates and their shared editor instance");
    check_short_run(&ui.document, run);
    assert!(!run.left_out.is_empty());
    let block = short_run::checklist(run);
    let doc_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(HUMAN_RUN);
    let doc = std::fs::read_to_string(&doc_path).unwrap();
    let start = doc.find(OPEN).expect("the checklist's opening marker") + OPEN.len();
    let end = doc.find(CLOSE).expect("the checklist's closing marker");
    let written = format!("\n{block}\n");
    if std::env::var_os("DESEN_WRITE_HUMAN_RUN").is_some() {
        std::fs::write(&doc_path, format!("{}{written}{}", &doc[..start], &doc[end..])).unwrap();
    } else {
        assert!(
            doc[start..end] == written,
            "{HUMAN_RUN} is not the short run's checklist; write it with DESEN_WRITE_HUMAN_RUN=1"
        );
    }
}

/// What the short run leaves, from its document: K's `tool-button.dsn`,
/// notes aside, and each thing of the toolbar with K's lines but the ones
/// left out.
fn check_short_run(document: &desen_core::value::Value, run: &short_run::ShortRun) {
    let (expected, _) = oracle::expected(answer_key());
    let files = oracle::format_package(document);
    for path in ["templates/tool-button.dsn", "templates/toolbar.dsn"] {
        assert!(files[path] == expected[path], "{path} is K's");
    }
    let key = AnswerKey::new(answer_key());
    let (_, folder) =
        ui::parsed(files.iter().map(|(p, b)| (p.clone(), Content::from_bytes(p, b.clone()))).collect());
    let built = &folder.package;
    let file = "templates/editor-workspace.dsn";
    let ours = ui::page_things(built, file);
    let theirs = ui::page_things(key.package(), file);
    let mut toolbar = 0;
    for (id, _, thing) in theirs.into_iter().filter(|(id, ..)| short_run::builds(id)) {
        toolbar += 1;
        let (_, _, rebuilt) = ours.iter().find(|(i, ..)| *i == id).unwrap_or_else(|| panic!("{id} is built"));
        let lines = |t: &desen_core::syntax::document::Thing, skip: bool| -> Vec<String> {
            t.properties
                .iter()
                .map(|(k, m)| format!("{id}@{k}: {}", ui::shown(k, &m.value)))
                .filter(|l| !skip || !run.left_out.iter().any(|(out, _)| out == l))
                .collect()
        };
        assert_eq!(lines(rebuilt, false), lines(thing, true), "the lines of {id}");
    }
    assert_eq!(toolbar, 1, "the editor definition holds one toolbar instance");
}

/// The short run through the running playground's UI, as the founder does
/// it: every step shows what it should, and it leaves what the short run
/// says (`check_short_run`).
#[test]
fn the_human_short_run_plays_through_the_ui() {
    let started = std::time::Instant::now();
    let mut driver = driver::Driver::launch(playground_scenario::archive());
    for (i, step) in short().steps.iter().enumerate() {
        if let Err(why) = driver.perform(step) {
            panic!("step {}. {}\n  {why}", i + 1, step.act.describe());
        }
    }
    check_short_run(&driver.document(), short());
    println!("{} steps through the UI in {:.2} s", short().steps.len(), started.elapsed().as_secs_f64());
}

/// Returning to the root after building the first nested branch must
/// reveal its Layers row inside the panel's actual scroll viewport.
#[test]
fn the_rebuild_adds_after_its_first_nested_branch() {
    let mut driver = driver::Driver::launch(playground_scenario::archive());
    let mut root_adds = 0;
    for (i, step) in steps().iter().enumerate() {
        if let Err(why) = driver.perform(step) {
            panic!("step {}. {}\n  {why}", i + 1, step.act.describe());
        }
        if matches!(&step.act, script::Act::Add { inside } if inside == playground_scenario::SOURCE) {
            root_adds += 1;
            if root_adds == 2 {
                return;
            }
        }
    }
    panic!("the script never returns to the root after its first branch");
}

/// One play of the script S through the running playground's UI.
struct UiRun {
    /// `format-package($document).files`, `$document` read once at the end.
    files: Files,
    /// A line per tick output (`driver::Trace`).
    trace: Vec<String>,
    /// The things clicked on the canvas, by page.
    clicked: Vec<(String, Vec<String>)>,
    inputs: usize,
    ticks: usize,
    took: std::time::Duration,
}

/// Plays S in the playground launched on `archive`, as
/// `the_playground_rebuilds_itself_through_its_own_ui` says, keeping a
/// trace of every tick output.
fn run_ui(archive: Vec<u8>) -> Result<UiRun, String> {
    let steps = steps();
    let started = std::time::Instant::now();
    let key = AnswerKey::new(answer_key());
    let mut driver = driver::Driver::launch_traced(archive);
    for (i, step) in steps.iter().enumerate() {
        driver.at(&format!("step {}", i + 1));
        let leaves = matches!(
            step.act,
            script::Act::NewProject { .. } | script::Act::Create { .. } | script::Act::Open { .. }
        );
        let done = if leaves { driver.check_layers_so_far(key.package()) } else { Ok(()) };
        if let Err(why) = done.and_then(|()| driver.perform(step)) {
            return Err(format!("step {}. {}\n  {why}", i + 1, step.act.describe()));
        }
    }
    driver.check_layers_so_far(key.package())?;
    driver.at("pages");
    let clicked = driver.check_pages(&key)?;
    let (trace, inputs, ticks) = (driver.trace().to_vec(), driver.inputs, driver.ticks);
    let files = oracle::format_package(&driver.document());
    Ok(UiRun { files, trace, clicked, inputs, ticks, took: started.elapsed() })
}

/// S played through the UI of the playground launched on K, once for the
/// tests of this file, failed or not.
fn run_on_k() -> &'static UiRun {
    static RUN: OnceLock<Result<UiRun, String>> = OnceLock::new();
    match RUN.get_or_init(|| run_ui(playground_scenario::archive())) {
        Ok(run) => run,
        Err(why) => panic!("the run on K: {why}"),
    }
}

/// A package's archive, as the shell loads it.
fn archive_of(files: &Files) -> Vec<u8> {
    let entries = files
        .iter()
        .map(|(path, bytes)| desen_core::base::archive::Entry { path: path.clone(), bytes: bytes.clone() })
        .collect();
    desen_core::base::archive::Archive::from_entries(entries).unwrap().to_bytes()
}

/// C1' through the UI: the script played in the running playground by
/// presses, wheels and typing alone, reading only what each tick gives
/// back, checking after every act what a person sees, then every page's
/// Layers and a few drawn nodes on its canvas. The editor's `$document`,
/// read once at the end, is K byte for byte, notes aside. It takes minutes,
/// so scripts/check.sh runs it in release, with B1 and B2, which reuse its
/// run: `cargo test --release -p desen-app-tests --test app_rebuild
/// -- --ignored`.
#[test]
#[ignore]
fn the_playground_rebuilds_itself_through_its_own_ui() {
    let run = run_on_k();
    println!(
        "{} steps through the UI in {:.2} s: {} inputs, {} ticks",
        steps().len(),
        run.took.as_secs_f64(),
        run.inputs,
        run.ticks
    );
    for (file, things) in &run.clicked {
        println!("  {file}: clicked on the canvas {things:?}");
    }
    let (c1, _) = compare::c1(&run.files, answer_key());
    if let Err(why) = c1 {
        panic!("{why}");
    }
}

/// B1: the playground X rebuilt through its own UI browses like K. The
/// `browse` scenario launched on X's archive and on K's gives the same
/// line for every tick output (frame, pixels, semantics, requests, input
/// results, schedule and diagnostics); only the load line differs, as the
/// archives do. Then writes the frames of the §3.2 visual review.
#[test]
#[ignore]
fn the_rebuilt_playground_browses_like_the_original() {
    let started = std::time::Instant::now();
    let x = archive_of(&run_on_k().files);
    let rebuilt = std::time::Instant::now();
    let browsed = |archive: Vec<u8>| -> Vec<String> {
        let mut session = playground_scenario::Session::launch_archive(archive, Vec::new(), true);
        playground_scenario::browse(&mut session);
        assert!(session.stored.is_empty(), "the editor stores nothing");
        session.digest().iter().filter(|l| !l.starts_with("load: ")).cloned().collect()
    };
    let (on_k, on_x) = (browsed(playground_scenario::archive()), browsed(x.clone()));
    assert!(on_k.len() > 100, "{} lines", on_k.len());
    assert_same_lines("browsing K", &on_k, "browsing X", &on_x);
    review_frames(x);
    println!(
        "B1: {} tick outputs the same, browsed and framed in {:.2} s (after the run on K, {:.2} s in all)",
        on_k.len(),
        rebuilt.elapsed().as_secs_f64(),
        started.elapsed().as_secs_f64()
    );
}

/// B2, the fixpoint: S played through the UI of the playground launched on
/// X rebuilds X, byte for byte, and the build sessions on K and on X give
/// the same frames, pixels, semantics, requests, input results, schedules
/// and diagnostics, tick for tick (`driver::Trace`).
///
/// X is known before the run on K ends: C1' says that run leaves K with
/// its notes stripped. So the build on X starts from that package, beside
/// the run on K when the tests run together, and the test checks at the
/// end that the run on K left exactly the package the build started from.
#[test]
#[ignore]
fn the_rebuilt_playground_rebuilds_itself() {
    let started = std::time::Instant::now();
    let (x, _) = oracle::expected(answer_key());
    let on_x = run_ui(archive_of(&x)).unwrap_or_else(|why| panic!("the build on X: {why}"));
    let on_k = run_on_k();
    if let Err(why) = compare::same(&on_k.files, &x) {
        panic!("the build on X did not start from the package the run on K left: {why}");
    }
    assert_same(&on_x.files, &x);
    assert!(on_k.trace.len() > 1000, "{} lines", on_k.trace.len());
    assert_same_lines("the build on K", &on_k.trace, "the build on X", &on_x.trace);
    println!(
        "B2: X2 = X, {} tick outputs the same; the build on X took {:.2} s ({:.2} s in all)",
        on_k.trace.len(),
        on_x.took.as_secs_f64(),
        started.elapsed().as_secs_f64()
    );
}

/// Two traces line for line, else the first line where they part.
fn assert_same_lines(a_name: &str, a: &[String], b_name: &str, b: &[String]) {
    if let Some(at) = a.iter().zip(b).position(|(a, b)| a != b) {
        panic!("tick output {} differs:\n  {a_name}: {}\n  {b_name}: {}", at + 1, a[at], b[at]);
    }
    assert_eq!(a.len(), b.len(), "{a_name} has {} tick outputs, {b_name} {}", a.len(), b.len());
}

/// Validate the post-build canvas checks directly on K, without first
/// rebuilding all of K through the UI.
#[test]
fn the_page_review_selects_all_roots_and_clicks_drawn_nodes() {
    let k = AnswerKey::new(answer_key());
    let mut driver = driver::Driver::launch(playground_scenario::archive());
    driver.pan_canvas(desen_frame::Point { x: 320.0, y: 160.0 });
    let pages = driver.check_pages(&k).unwrap();
    assert_eq!(pages.len(), k.package().pages.len() + k.package().templates.len());
    for (file, clicked) in pages {
        let things = ui::page_things(k.package(), &file);
        assert!(clicked.iter().all(|id| things.iter().any(|(source, _, _)| source == id)));
        driver.perform(&Step { act: script::Act::Open { file }, mistake: None }).unwrap();
        for (identity, depth, _) in things {
            if depth == 0 {
                driver
                    .perform(&Step { act: script::Act::Select { thing: identity }, mistake: None })
                    .unwrap();
            }
        }
    }
}

/// The visual review uses the same source, canvas and runtime identities
/// on K as it does on the rebuilt editor.
#[test]
fn the_visual_review_frames_the_original() {
    review_frames(playground_scenario::archive());
}

/// The frames of the §3.2 visual review, of the playground X launched on
/// its own archive, in `target/engine-tests/`: `rebuild-launch.png`;
/// `rebuild-page-<name>.png` for every page opened from Pages, each once
/// Layers shows that page's independent roots; `rebuild-selected-selection.png`, the
/// selection frame on the drawn toolbar's `select` tool, selected from
/// Layers (the plan's `selected` example is gone, app/docs/version-1.md); and
/// `rebuild-entered-instance.png`, the frame on the `name` inside a Pages
/// row of the drawn `in-use` editor, entered one child per double-click.
fn review_frames(x: Vec<u8>) {
    use desen_frame::Point;
    use playground_scenario::{EDITOR_ROOT, H, SOURCE, Session, W};
    let save = |session: &Session, name: &str| png::write(name, W, H, &session.pixels);
    // The selection frame the workspace draws, where it is.
    let mark = |session: &Session| {
        let selection = format!("{EDITOR_ROOT}/.stage/workspace/selection");
        session.find(|i| i == selection).and_then(|t| session.engine.bounds(t))
    };
    let assert_frame = |actual: Option<desen_core::layout::Rect>,
                        expected: Option<desen_core::layout::Rect>,
                        message: &str| {
        match (actual, expected) {
            (Some(a), Some(b)) => assert!(
                [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height]
                    .into_iter()
                    .all(|difference| difference.abs() < 1e-9),
                "{message}: {a:?} != {b:?}"
            ),
            pair => assert_eq!(pair.0, pair.1, "{message}"),
        }
    };
    // Canvas positions are authored page data. Bring the specific copy
    // into the current canvas viewport before taking its review frame.
    let reveal = |session: &mut Session, root: &str, id: &str| {
        for _ in 0..20 {
            let canvas = session
                .engine
                .bounds(session.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace")).unwrap())
                .unwrap();
            let b = session.engine.bounds(session.drawn(root, id)).unwrap();
            if b.x >= canvas.x + 12.0
                && b.y >= canvas.y + 12.0
                && b.x + b.width <= canvas.x + canvas.width - 12.0
                && b.y + b.height <= canvas.y + canvas.height - 12.0
            {
                return;
            }
            let center = Point {
                x: (canvas.x + canvas.width / 2.0) as f32,
                y: (canvas.y + canvas.height / 2.0) as f32,
            };
            session.pan(
                center,
                Point {
                    x: (b.x + b.width / 2.0) as f32 - center.x,
                    y: (b.y + b.height / 2.0) as f32 - center.y,
                },
            );
        }
        panic!("the canvas did not pan `{id}` into view");
    };
    let mut session = Session::launch_archive(x, Vec::new(), false);
    session.settle();
    save(&session, "rebuild-launch");
    let k = AnswerKey::new(answer_key());
    for (name, file) in ui::pages(k.package()) {
        let row = session.page_row(&name);
        session.select_row(row);
        session.settle();
        for (identity, depth, _) in ui::page_things(k.package(), &file) {
            if depth == 0 {
                session.layer_row(&identity);
            }
        }
        save(&session, &format!("rebuild-page-{name}"));
    }
    session.select_row(session.page_row("playground"));
    session.settle();
    session.select_row(session.page_row("toolbar"));
    let row = session.layer_row("templates/toolbar.dsn#toolbar/select");
    session.select_row(row);
    let toolbar_root = "templates/toolbar.dsn#toolbar[select]";
    let select = format!("{toolbar_root}/select");
    reveal(&mut session, toolbar_root, &select);
    let drawn = session.engine.bounds(session.drawn(toolbar_root, &select));
    assert_frame(mark(&session), drawn, "the frame is on the drawn `select`");
    let b = drawn.unwrap();
    assert!(b.x >= 0.0 && b.y >= 0.0 && b.x + b.width <= f64::from(W) && b.y + b.height <= f64::from(H));
    save(&session, "rebuild-selected-selection");

    // Open the shared editor definition, then pan its `in-use` example
    // left of where the Properties panel opens.
    session.select_row(session.page_row("editor-workspace"));
    session.settle();
    let in_use = format!("{SOURCE}[in-use]");
    let page = format!("{in_use}/sidebar/pages-panel/page[\"home\"]");
    let name = format!("{page}/.body/name/label");
    reveal(&mut session, &in_use, &name);
    session.click_drawn(&in_use, &name);
    session.settle();
    assert_frame(mark(&session), session.engine.bounds(session.drawn(&in_use, &page)), "the instance's root");
    // Selecting opens Properties and changes the available canvas width.
    reveal(&mut session, &in_use, &name);
    for _ in 0..3 {
        session.double_click_drawn(&in_use, &name);
        session.settle();
    }
    assert_frame(
        mark(&session),
        session.engine.bounds(session.drawn(&in_use, &name)),
        "three double-clicks entered the row body, name and label",
    );
    save(&session, "rebuild-entered-instance");
}
