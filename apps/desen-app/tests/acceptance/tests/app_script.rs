//! The authoring script that turns one package into another through the
//! App's visible controls (`script`), and what it must keep: the answer key
//! K (the App's own package, used here as a large fixture) is canonical and
//! checked, the coverage guard names a construct no act builds, other
//! packages and declaration files are written through their controls, a
//! wrong act is refused and changes nothing, the script's rows are the
//! running editor's, the cloud trace follows projects made after the seed,
//! and the page and visual reviews select and frame the original App. The
//! line that rebuilt the App from scratch through its own UI was removed on
//! 16 October; `app_authoring.rs` applies a change to a saved project
//! through the same controls.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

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
#[path = "playground_rebuild/ui.rs"]
mod ui;

#[path = "support/png.rs"]
mod png;

use std::rc::Rc;

use desen_core::editor::{Command, Editor, LineRef, ThingRef};
use desen_core::schema::{self, Class};
use desen_core::syntax::document::Content;
use oracle::Files;
use script::{AnswerKey, Mistake, Step};
use ui::{Outcome, Ui};

/// The saved package's exact files, as `archive_folder` reads them.
fn saved_key() -> Vec<(String, Content)> {
    let archive = desen_core::base::archive::Archive::read(&playground_scenario::archive()).unwrap();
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

/// P1–P3: K is canonical (as `roundtrip.rs::playground_is_canonical` also
/// holds), `desen check` finds nothing in it, and each thing's lines of a
/// shorthand group are already their minimal cover (08 §8.10 item 4): the
/// editor, writing any of them again with K's notes stripped, as the
/// rebuild writes them, writes the thing's lines as they are.
#[test]
fn the_answer_key_is_canonical_checked_and_minimally_covered() {
    let files = saved_key();
    let bytes: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(p, c)| (p.clone(), c.bytes().expect("the package file has embedded bytes").to_vec()))
        .collect();
    let (package, diagnostics) = desen_core::check::check_files(&bytes);
    assert!(diagnostics.is_empty(), "P2: `desen check` finds nothing: {diagnostics:#?}");
    let mut package = package.unwrap();
    let draft = answer_key();
    for ((saved_path, saved), (draft_path, drafted)) in files.iter().zip(&draft) {
        assert_eq!(saved_path, draft_path);
        if saved_path != "package.dsn" {
            assert_eq!(
                saved.bytes().expect("the saved file has embedded bytes"),
                drafted.bytes().expect("the drafted file has embedded bytes"),
                "every design file stays byte exact"
            );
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
        let bytes: Vec<(String, Vec<u8>)> = files
            .iter()
            .map(|(p, c)| (p.clone(), c.bytes().expect("the package file has embedded bytes").to_vec()))
            .collect();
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
    let files = package(&[
        ("package.dsn", PACKAGE),
        (
            "pages/home.dsn",
            "page home\n\nthing home\n  structure.screen: true\n\n  thing label\n    content.text.value: \"x\"\n",
        ),
    ]);
    let steps = script::generate(&AnswerKey::new(files.clone())).unwrap();
    let replayed = oracle::replay(files.clone(), &steps);
    assert!(replayed.failures.is_empty(), "{:#?}", replayed.failures);
    assert_same(&replayed.files, &oracle::expected(files).0);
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

/// A package's archive, as the shell loads it.
fn archive_of(files: &Files) -> Vec<u8> {
    let entries = files
        .iter()
        .map(|(path, bytes)| desen_core::base::archive::Entry { path: path.clone(), bytes: bytes.clone() })
        .collect();
    desen_core::base::archive::Archive::from_entries(entries).unwrap().to_bytes()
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
/// Layers (the plan's `selected` example is gone, apps/desen-app/docs/version-1.md); and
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
