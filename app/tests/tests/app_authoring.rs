//! Development-only authoring through the App's visible controls.
//!
//! DESEN_AUTHORING_TARGET is a proposed desen.package folder.
//! DESEN_AUTHORING_PROJECT is the actual designer project, with history beside
//! desen.package. The ignored runner changes that project through real UI acts.
//! DESEN_AUTHORING_EDITOR optionally chooses a separate App runtime package.
//! An empty/missing project is created through New project and Save controls.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

#[path = "playground_rebuild/driver.rs"]
mod driver;
#[path = "playground_rebuild/layers.rs"]
mod layers;
#[path = "playground_scenario/mod.rs"]
mod playground_scenario;
#[path = "playground_rebuild/script.rs"]
mod script;
#[path = "playground_rebuild/ui.rs"]
mod ui;

use std::path::Path;
use std::time::{Duration, Instant};

use desen_core::base::archive::archive_folder;
use desen_core::syntax::document::Content;
use script::AnswerKey;

fn key(path: &Path) -> AnswerKey {
    let archive = archive_folder(path).expect("read the source package");
    let bytes =
        archive.entries().iter().map(|entry| (entry.path.clone(), entry.bytes.clone())).collect::<Vec<_>>();
    let (_, diagnostics) = desen_core::check::check_files(&bytes);
    assert!(!diagnostics.iter().any(|diagnostic| diagnostic.is_error()), "{diagnostics:#?}");
    AnswerKey::new(
        archive
            .into_entries()
            .into_iter()
            .map(|entry| {
                let content = Content::from_bytes(&entry.path, entry.bytes);
                (entry.path, content)
            })
            .collect(),
    )
}

fn input_path(path: impl AsRef<Path>) -> std::path::PathBuf {
    let path = path.as_ref();
    if path.is_absolute() {
        path.to_owned()
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)
    }
}

#[test]
#[ignore]
fn proposed_patch_uses_only_supported_ui_controls() {
    let proposed =
        input_path(std::env::var_os("DESEN_AUTHORING_TARGET").expect("DESEN_AUTHORING_TARGET is required"));
    let project =
        input_path(std::env::var_os("DESEN_AUTHORING_PROJECT").expect("DESEN_AUTHORING_PROJECT is required"));
    let before = key(&project.join("desen.package"));
    let after = key(&proposed);
    let steps = script::generate_patch(&before, &after)
        .unwrap_or_else(|why| panic!("patch refused:\n{}", why.join("\n")));
    let mut actual = ui::Ui::launch(before.files);
    for step in &steps {
        let outcome = step.act.perform(&mut actual);
        assert!(
            matches!(outcome, ui::Outcome::Done | ui::Outcome::Unchanged),
            "{}: {outcome:?}",
            step.act.describe()
        );
    }
    assert_eq!(
        script::canonical_files(&actual.document).unwrap(),
        script::canonical_files(&ui::parsed(after.files).0).unwrap()
    );
    if let Some(path) = std::env::var_os("DESEN_AUTHORING_SCRIPT") {
        std::fs::write(input_path(path), script::checklist(&steps)).expect("write the review checklist");
    }
    println!("Validated {} finite UI acts", steps.len());
}

#[test]
#[ignore]
fn apply_target_through_real_app() {
    let proposed = std::env::var_os("DESEN_AUTHORING_TARGET").expect("DESEN_AUTHORING_TARGET is required");
    let project = std::env::var_os("DESEN_AUTHORING_PROJECT").expect("DESEN_AUTHORING_PROJECT is required");
    let project = input_path(project);
    let project = project.as_path();
    let started = Instant::now();
    let after = key(&input_path(proposed));
    let existing = project.join("desen.package").is_dir();
    let steps = if existing {
        script::generate_patch(&key(&project.join("desen.package")), &after)
    } else {
        script::generate(&after)
    }
    .unwrap_or_else(|why| panic!("patch refused:\n{}", why.join("\n")));
    let expected = script::canonical_files(&ui::parsed(after.files.clone()).0).unwrap();
    if let Some(path) = std::env::var_os("DESEN_AUTHORING_SCRIPT") {
        std::fs::write(input_path(path), script::checklist(&steps)).expect("write the review checklist");
    }
    assert!(!steps.is_empty(), "the proposed package is already saved");
    println!("Authoring {} UI acts from the existing project", steps.len());
    let editor = std::env::var_os("DESEN_AUTHORING_EDITOR").map(input_path).unwrap_or_else(|| {
        if existing {
            project.join("desen.package")
        } else {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../project/desen.package")
        }
    });
    let app = archive_folder(&editor).unwrap().to_bytes();
    let mut driver = if existing {
        driver::Driver::start_with_store(app, project)
    } else {
        driver::Driver::start_with_empty_store(app, project)
    }
    .expect("launch the App with the chosen Store");
    for (index, step) in steps.iter().enumerate() {
        assert!(started.elapsed() < Duration::from_secs(45 * 60), "authoring exceeded 45 minutes");
        driver.at(&format!("{}: {}", index + 1, step.act.describe()));
        driver
            .perform(step)
            .unwrap_or_else(|why| panic!("act {}: {}\n{why}", index + 1, step.act.describe()));
        if index % 20 == 0 || index + 1 == steps.len() {
            println!("{}/{} acts, {:.1}s", index + 1, steps.len(), started.elapsed().as_secs_f64());
        }
    }
    driver.save_project().expect("press the real Save control and finish its Store reply");
    let actual = script::canonical_files(&driver.document()).unwrap();
    assert_eq!(actual, expected, "the running editor must contain the proposed package");
    let store = desen_store::Store::open(project).expect("reopen the saved project");
    assert_eq!(store.read(None).unwrap(), expected, "the Store must contain the proposed package");
    println!(
        "Saved {} through the App in {:.1}s; {}",
        project.display(),
        started.elapsed().as_secs_f64(),
        store.receipt().id
    );
}

#[test]
#[ignore]
fn apply_target_to_existing_account_project_through_real_app() {
    let proposed = input_path(std::env::var_os("DESEN_AUTHORING_TARGET").expect("DESEN_AUTHORING_TARGET"));
    let editor = input_path(std::env::var_os("DESEN_AUTHORING_EDITOR").expect("DESEN_AUTHORING_EDITOR"));
    let bindings =
        input_path(std::env::var_os("DESEN_AUTHORING_BINDINGS").expect("DESEN_AUTHORING_BINDINGS"));
    let jar = input_path(std::env::var_os("DESEN_AUTHORING_COOKIE_JAR").expect("DESEN_AUTHORING_COOKIE_JAR"));
    let origin = std::env::var("DESEN_AUTHORING_ORIGIN").expect("DESEN_AUTHORING_ORIGIN");
    let id = std::env::var("DESEN_AUTHORING_PROJECT_ID").expect("DESEN_AUTHORING_PROJECT_ID");
    let open = || {
        driver::Driver::start_with_http(
            archive_folder(&editor).unwrap().to_bytes(),
            &origin,
            std::fs::read(&bindings).expect("read ordinary bindings"),
            &jar,
            &id,
        )
    };
    let mut driver = open().expect("open the selected account project through its visible row");
    let actual = script::canonical_files(&driver.document()).unwrap();
    let before = AnswerKey::new(
        actual
            .into_iter()
            .map(|(path, bytes)| {
                let content = Content::from_bytes(&path, bytes);
                (path, content)
            })
            .collect(),
    );
    let after = key(&proposed);
    let expected = script::canonical_files(&ui::parsed(after.files.clone()).0).unwrap();
    let steps = script::generate_patch(&before, &after)
        .unwrap_or_else(|why| panic!("remote patch refused:\n{}", why.join("\n")));
    if let Some(path) = std::env::var_os("DESEN_AUTHORING_SCRIPT") {
        std::fs::write(input_path(path), script::checklist(&steps))
            .expect("write the account patch checklist");
    }
    let started = Instant::now();
    for (index, step) in steps.iter().enumerate() {
        assert!(started.elapsed() < Duration::from_secs(45 * 60), "account authoring exceeded 45 minutes");
        driver.perform(step).unwrap_or_else(|why| panic!("act {} {}: {why}", index + 1, step.act.describe()));
        if index % 20 == 0 || index + 1 == steps.len() {
            println!("{}/{} account UI acts", index + 1, steps.len());
        }
    }
    driver.save_project().expect("press actual Save now and finish its authenticated HTTP response");
    assert_eq!(script::canonical_files(&driver.document()).unwrap(), expected);
    let snapshot = driver.saved_snapshot().expect("the actual server returned its saved snapshot");
    assert_eq!(snapshot.get("id"), Some(&desen_core::base::json::Json::String(id.clone())));
    assert_eq!(desen_app_server::decode_files(snapshot.get("files").unwrap()).unwrap(), expected);
    if let Some(path) = std::env::var_os("DESEN_AUTHORING_RECEIPT") {
        std::fs::write(input_path(path), snapshot.to_text())
            .expect("write the non-credential saved snapshot");
    }
    // A fresh session of the real App opens the saved project and shows the saved design.
    let mut reopened = open().expect("a fresh session opens the saved project through its visible row");
    assert_eq!(
        script::canonical_files(&reopened.document()).unwrap(),
        expected,
        "the fresh session shows it"
    );
    drop(reopened);
    println!("Saved revision {:?}; a fresh session reopened it equal", snapshot.get("revision"));
    if std::env::var("DESEN_AUTHORING_PUBLISH").as_deref() == Ok("1") {
        let receipt = driver.publish_saved_project().expect("press Publish selected revision and Save now");
        for key in ["identity", "version", "hash"] {
            println!("{key}: {:?}", receipt.get(key));
        }
    }
}

/// Chooses the account project's publish targets with the visible toggles
/// (DESEN_AUTHORING_PUBLISH_TARGETS, comma-separated: web, macos_app,
/// macos_package, ios); a fresh session then reads the same choice.
#[test]
#[ignore]
fn choose_publish_targets_of_existing_account_project_through_real_app() {
    let editor = input_path(std::env::var_os("DESEN_AUTHORING_EDITOR").expect("DESEN_AUTHORING_EDITOR"));
    let bindings =
        input_path(std::env::var_os("DESEN_AUTHORING_BINDINGS").expect("DESEN_AUTHORING_BINDINGS"));
    let jar = input_path(std::env::var_os("DESEN_AUTHORING_COOKIE_JAR").expect("DESEN_AUTHORING_COOKIE_JAR"));
    let origin = std::env::var("DESEN_AUTHORING_ORIGIN").expect("DESEN_AUTHORING_ORIGIN");
    let id = std::env::var("DESEN_AUTHORING_PROJECT_ID").expect("DESEN_AUTHORING_PROJECT_ID");
    let wanted = std::env::var("DESEN_AUTHORING_PUBLISH_TARGETS").expect("DESEN_AUTHORING_PUBLISH_TARGETS");
    let wanted = wanted.split(',').filter(|name| !name.is_empty()).collect::<Vec<_>>();
    let open = || {
        driver::Driver::start_with_http(
            archive_folder(&editor).unwrap().to_bytes(),
            &origin,
            std::fs::read(&bindings).expect("read ordinary bindings"),
            &jar,
            &id,
        )
        .expect("open the selected account project through its visible row")
    };
    let chosen = open().choose_publish_targets(&wanted).expect("choose the targets with the visible toggles");
    // A fresh session only opens Publish and reads; it toggles nothing.
    let read = open().read_publish_targets().expect("a fresh session opens Publish");
    assert_eq!(read, chosen, "a fresh session reads the kept targets");
    println!("Publish targets kept for {id}: {read:?}");
}

#[test]
#[ignore]
fn import_saved_project_to_account_through_real_app() {
    let project = input_path(std::env::var_os("DESEN_AUTHORING_PROJECT").expect("DESEN_AUTHORING_PROJECT"));
    let editor = input_path(std::env::var_os("DESEN_AUTHORING_EDITOR").expect("DESEN_AUTHORING_EDITOR"));
    let bindings =
        input_path(std::env::var_os("DESEN_AUTHORING_BINDINGS").expect("DESEN_AUTHORING_BINDINGS"));
    let jar = input_path(std::env::var_os("DESEN_AUTHORING_COOKIE_JAR").expect("DESEN_AUTHORING_COOKIE_JAR"));
    let origin = std::env::var("DESEN_AUTHORING_ORIGIN").expect("DESEN_AUTHORING_ORIGIN");
    let expected = script::canonical_files(&ui::parsed(key(&project.join("desen.package")).files).0).unwrap();
    let mut driver = driver::Driver::start_with_http_import(
        archive_folder(&editor).unwrap().to_bytes(),
        &origin,
        std::fs::read(bindings).expect("read ordinary bindings"),
        &jar,
        &project,
    )
    .expect("press Open project and consume the actual chosen folder's Store reply");
    driver.save_project().expect("Save the imported account project through its actual API response");
    assert_eq!(script::canonical_files(&driver.document()).unwrap(), expected);
    let snapshot = driver.saved_snapshot().expect("the server returned the saved account snapshot");
    assert_eq!(desen_app_server::decode_files(snapshot.get("files").unwrap()).unwrap(), expected);
    if let Some(path) = std::env::var_os("DESEN_AUTHORING_RECEIPT") {
        std::fs::write(input_path(path), snapshot.to_text()).expect("write the imported snapshot receipt");
    }
    if std::env::var("DESEN_AUTHORING_PUBLISH").as_deref() == Ok("1") {
        let receipt = driver.publish_saved_project().expect("Publish the account-owned saved revision");
        for key in ["identity", "version", "hash"] {
            println!("{key}: {:?}", receipt.get(key));
        }
    }
}

#[test]
#[ignore]
fn publish_saved_project_through_real_app() {
    let project =
        input_path(std::env::var_os("DESEN_AUTHORING_PROJECT").expect("DESEN_AUTHORING_PROJECT is required"));
    let editor =
        input_path(std::env::var_os("DESEN_AUTHORING_EDITOR").expect("DESEN_AUTHORING_EDITOR is required"));
    let token = input_path(
        std::env::var_os("DESEN_AUTHORING_REGISTRY_TOKEN").unwrap_or_else(|| "target/registry-token".into()),
    );
    let archive = archive_folder(&editor).expect("read the captured editor").to_bytes();
    let mut driver = driver::Driver::start_with_publication(archive, &project, &token)
        .expect("open the saved project with the local publication binding");
    let receipt = driver.publish_saved_project().expect("publish and save through the visible controls");
    let files = desen_app_server::decode_files(
        receipt.get("files").expect("publication contains its immutable files"),
    )
    .expect("decode the publication receipt");
    let store = desen_store::Store::open(&project).expect("reopen the project after Publish and Save");
    assert_eq!(store.read(None).unwrap(), files, "the real Save must persist the published package");
    let text = |key| match receipt.get(key) {
        Some(desen_core::base::json::Json::String(value)) => value.as_str(),
        _ => panic!("receipt has no {key}"),
    };
    println!(
        "Published {}@{} through the App; hash {}; saved {}",
        text("identity"),
        text("version"),
        text("hash"),
        store.receipt().id
    );
}

fn fixture(page: &str) -> AnswerKey {
    AnswerKey::new(vec![
        (
            "package.dsn".into(),
            Content::from_bytes(
                "package.dsn",
                b"desen 1\n\npackage test/authoring\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
            ),
        ),
        ("pages/home.dsn".into(), Content::from_bytes("pages/home.dsn", page.as_bytes().to_vec())),
    ])
}

#[test]
#[ignore]
fn authenticated_ui_smoke_opens_the_chosen_cloud_project() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../project/desen.package");
    let archive = archive_folder(&source).unwrap().to_bytes();
    let expected = script::canonical_files(&ui::parsed(key(&source).files).0).unwrap();
    let mut driver = driver::Driver::launch(archive);
    driver.check_faults().expect("the authenticated account project opens");
    driver.save_project().expect("the designed Save uses the authenticated backend");
    assert_eq!(script::canonical_files(&driver.document()).unwrap(), expected);
}

#[test]
fn patch_changes_values_adds_things_and_clears_properties() {
    let before = fixture("page home\n\nthing card\n  geometry.size: 80\n");
    let after = fixture(
        "page home\n\nthing card\n  geometry.size: 100\n\n  thing label\n    content.text.value: \"Added\"\n",
    );
    let steps = script::generate_patch(&before, &after).unwrap();
    assert!(!steps.iter().any(|step| matches!(step.act, script::Act::NewProject { .. })));
    assert!(steps.iter().any(
        |step| matches!(&step.act, script::Act::Set { key, text } if key == "geometry.size" && text == "100")
    ));
    assert!(steps.iter().any(|step| matches!(step.act, script::Act::Add { .. })));
    let removed = fixture("page home\n\nthing card\n");
    assert!(script::generate_patch(&before, &removed).unwrap().iter().any(|step|
        matches!(&step.act, script::Act::Set { key, text } if key == "geometry.size" && text.is_empty())));
}

#[test]
fn patch_removes_obsolete_subtrees_and_workspaces_through_delete_controls() {
    let mut before = fixture(
        "page home\n\nthing screen\n  structure.screen: true\n\n  thing panel\n    structure.instance: obsolete\n",
    );
    before.files.push((
        "templates/obsolete.dsn".into(),
        Content::from_bytes(
            "templates/obsolete.dsn",
            b"thing obsolete\n  structure.template: true\n\n  thing label\n    content.text.value: \"Old\"\n"
                .to_vec(),
        ),
    ));
    let before = AnswerKey::new(before.files);
    let after = fixture("page home\n\nthing screen\n  structure.screen: true\n");
    let steps = script::generate_patch(&before, &after).expect("existing Delete controls can remove both");
    assert_eq!(steps.iter().filter(|step| step.act.describe().contains("Delete")).count(), 2);
    let mut actual = ui::Ui::launch(before.files.clone());
    for step in &steps {
        assert!(matches!(step.act.perform(&mut actual), ui::Outcome::Done | ui::Outcome::Unchanged));
    }
    assert_eq!(
        script::canonical_files(&actual.document).unwrap(),
        script::canonical_files(&ui::parsed(after.files.clone()).0).unwrap()
    );

    let runtime = std::env::var_os("DESEN_APP_TEST_SOURCE")
        .map(input_path)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../project/desen.package"));
    let mut driver = driver::Driver::launch(archive_folder(&runtime).unwrap().to_bytes());
    for step in script::generate(&before).unwrap().iter().chain(&steps) {
        driver.perform(step).unwrap_or_else(|why| panic!("{}: {why}", step.act.describe()));
    }
    assert_eq!(
        script::canonical_files(&driver.document()).unwrap(),
        script::canonical_files(&ui::parsed(after.files).0).unwrap(),
        "the visible Delete controls reproduce the proposed package"
    );
}

#[test]
fn patch_deletes_a_declaration_and_its_sample_through_the_existing_control() {
    let mut before = fixture("page home\n\nthing card\n  geometry.size: 100\n");
    before.files.extend([
        (
            "contract.dsn".into(),
            Content::from_bytes("contract.dsn", b"action read-document(document: text): text\n".to_vec()),
        ),
        (
            "samples/read-document.dsn".into(),
            Content::from_bytes("samples/read-document.dsn", b"sample read-document\n".to_vec()),
        ),
    ]);
    let before = AnswerKey::new(before.files);
    let after = fixture("page home\n\nthing card\n  geometry.size: 100\n");
    let steps = script::generate_patch(&before, &after).expect("the existing declaration Delete control");
    assert!(steps.iter().any(|step| matches!(&step.act, script::Act::DeleteDeclaration { target } if target == "contract.dsn#action:read-document")));
    let mut actual = ui::Ui::launch(before.files.clone());
    for step in &steps {
        assert!(matches!(step.act.perform(&mut actual), ui::Outcome::Done | ui::Outcome::Unchanged));
    }
    let expected = script::canonical_files(&ui::parsed(after.files.clone()).0).unwrap();
    assert_eq!(script::canonical_files(&actual.document).unwrap(), expected);

    let runtime = std::env::var_os("DESEN_APP_TEST_SOURCE")
        .map(input_path)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../project/desen.package"));
    let mut driver = driver::Driver::launch(archive_folder(&runtime).unwrap().to_bytes());
    for step in script::generate(&before).unwrap().iter().chain(&steps) {
        driver.perform(step).unwrap_or_else(|why| panic!("{}: {why}", step.act.describe()));
    }
    assert_eq!(script::canonical_files(&driver.document()).unwrap(), expected);
}

#[test]
fn patch_updates_action_result_and_removes_obsolete_parameter_through_controls() {
    let mut before = fixture(
        "page home\n\nthing card\n  geometry.size: 100\n  structure.screen: true\n  events.custom: [press]\n  events.on.press: invoke publish(files: {})\n",
    );
    before.files.push((
        "contract.dsn".into(),
        Content::from_bytes("contract.dsn", b"action publish(files: map<file>): text\n".to_vec()),
    ));
    before = AnswerKey::new(before.files);
    let mut after = fixture(
        "page home\n\nthing card\n  geometry.size: 100\n  structure.screen: true\n  events.custom: [press]\n  events.on.press: invoke publish(project: \"chosen\", revision: \"current\")\n",
    );
    after.files.push((
        "contract.dsn".into(),
        Content::from_bytes(
            "contract.dsn",
            b"action publish(project: text, revision: text): number\n".to_vec(),
        ),
    ));
    after = AnswerKey::new(after.files);
    let steps = script::generate_patch(&before, &after).unwrap();
    assert!(steps.iter().any(|step| matches!(&step.act, script::Act::RemoveDeclaration { target } if target.ends_with("/param:files"))));
    assert!(steps.iter().any(|step| matches!(&step.act, script::Act::SetDeclaration { target, text } if target.ends_with("/result") && text == "number")));
    let clear = steps
        .iter()
        .position(|step| matches!(&step.act, script::Act::Set { text, .. } if text.is_empty()))
        .unwrap();
    let declaration =
        steps.iter().position(|step| matches!(&step.act, script::Act::RemoveDeclaration { .. })).unwrap();
    assert!(clear < declaration, "clear obsolete calls before changing the contract");
}

#[test]
#[ignore]
fn durable_ui_smoke_uses_a_temporary_project() {
    let path = std::env::temp_dir().join(format!("desen-authoring-smoke-{}", std::process::id()));
    assert!(!path.exists(), "smoke directory already exists: {}", path.display());
    std::fs::create_dir(&path).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(path.clone());
    let source = std::env::var_os("DESEN_AUTHORING_EDITOR")
        .map(input_path)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../project/desen.package"));
    let mut files = archive_folder(&source)
        .unwrap()
        .into_entries()
        .into_iter()
        .map(|entry| (entry.path, entry.bytes))
        .collect::<desen_store::Files>();
    let store = desen_store::Store::create(&path, "desen.package", &files, 1).unwrap();
    let initial = store.receipt().id.clone();
    drop(store);
    let before = key(&path.join("desen.package"));
    let label_path = "templates/example-name.dsn";
    let modified = String::from_utf8(files[label_path].clone())
        .unwrap()
        .replace("content.text.size: 11", "content.text.size: 12");
    files.insert(label_path.into(), modified.into_bytes());
    files.insert(
        "pages/authoring-probe.dsn".into(),
        b"page authoring-probe\n\nthing card\n  geometry.size: 80\n  appearance.fill.color: #123456\n"
            .to_vec(),
    );
    let after = AnswerKey::new(
        files
            .into_iter()
            .map(|(path, bytes)| {
                let content = Content::from_bytes(&path, bytes);
                (path, content)
            })
            .collect(),
    );
    let steps = script::generate_patch(&before, &after).unwrap();
    let expected = script::canonical_files(&ui::parsed(after.files).0).unwrap();
    let mut driver =
        driver::Driver::start_with_store(archive_folder(&source).unwrap().to_bytes(), &path).unwrap();
    for (index, step) in steps.iter().enumerate() {
        driver
            .perform(step)
            .unwrap_or_else(|why| panic!("smoke act {} {}: {why}", index + 1, step.act.describe()));
    }
    driver.save_project().unwrap();
    assert_eq!(script::canonical_files(&driver.document()).unwrap(), expected);
    let store = desen_store::Store::open(&path).unwrap();
    assert_ne!(store.receipt().id, initial);
    assert_eq!(store.read(None).unwrap(), expected);
    assert!(store.history().unwrap().len() > 1);

    let new_path = path.join("new-project");
    let target = fixture("page home\n\nthing card\n  geometry.size: 100\n  appearance.fill.color: #123456\n");
    let steps = script::generate(&target).unwrap();
    let expected = script::canonical_files(&ui::parsed(target.files).0).unwrap();
    let mut driver =
        driver::Driver::start_with_empty_store(archive_folder(&source).unwrap().to_bytes(), &new_path)
            .unwrap();
    assert!(!new_path.join("history").exists());
    for (index, step) in steps.iter().enumerate() {
        driver
            .perform(step)
            .unwrap_or_else(|why| panic!("new project act {} {}: {why}", index + 1, step.act.describe(),));
    }
    assert!(!new_path.join("history").exists(), "source stays in the running App until Save");
    driver.save_project().unwrap();
    assert_eq!(script::canonical_files(&driver.document()).unwrap(), expected);
    assert_eq!(desen_store::Store::open(new_path).unwrap().read(None).unwrap(), expected);
}
