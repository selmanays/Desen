#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;

fn image_file(name: &str, mime: &str, bytes: &[u8]) -> Json {
    object(vec![("name", text(name)), ("mime", text(mime)), ("base64", text(&base64::encode(bytes)))])
}

fn import(name: &str, file: Json) -> Json {
    object(vec![("op", text("add-asset")), ("folder", text("images")), ("name", text(name)), ("file", file)])
}

fn bind(name: &str) -> Json {
    set("pages/home.dsn#home/title@content.image.source", object(vec![("$desen", text(name))]))
}

#[test]
fn selected_image_original_bytes_survive_source_format_checkpoint_and_fresh_open() {
    for (name, mime, bytes, extension) in [
        ("selected.png", "image/png", &include_bytes!("asset_import_fixtures/portrait.png")[..], "png"),
        ("selected.jpg", "image/jpeg", &include_bytes!("asset_import_fixtures/portrait.jpg")[..], "jpg"),
    ] {
        let mut session = Session::new();
        result(&open(&mut session, Vec::new()));
        let applied = edit(
            &mut session,
            "apply",
            vec![import("portrait", image_file(name, mime, bytes)), bind("portrait")],
        );
        let applied = result(&applied);
        let path = format!("assets/images/portrait.{extension}");
        let asset = applied.get("files").unwrap().get(&path).unwrap();
        assert_eq!(
            base64::decode(match asset.get("base64").unwrap() {
                Json::String(s) => s,
                _ => panic!("base64"),
            })
            .unwrap(),
            bytes
        );
        assert!(source(applied, "pages/home.dsn").contains("content.image: portrait"));
        assert_eq!(applied.get("diagnostics"), Some(&Json::Array(Vec::new())));
        let saved = session.change_set_files().unwrap();
        assert_eq!(saved.pending, 0, "The accepted file command must close a replay-verified checkpoint.");
        assert_eq!(saved.files[&path], bytes);
        assert!(!saved.files.keys().any(|path| path.starts_with("history/")));
        let mut reopened = Session::new();
        let fresh = call(&mut reopened, "open", vec![("files", applied.get("files").unwrap().clone())]);
        let fresh = result(&fresh);
        assert_eq!(fresh.get("files"), applied.get("files"));
        assert_eq!(fresh.get("diagnostics"), Some(&Json::Array(Vec::new())));
        let formatted = call(&mut reopened, "format", Vec::new());
        assert_eq!(result(&formatted).get("files"), applied.get("files"));
    }
}

#[test]
fn image_import_and_invalid_source_edit_rollback_the_whole_transaction() {
    let bytes = include_bytes!("asset_import_fixtures/portrait.png");
    let mut session = Session::new();
    let opened = open(&mut session, Vec::new());
    let before = result(&opened).get("files").unwrap().clone();
    let revision = session.revision().unwrap();
    let response = edit(
        &mut session,
        "apply",
        vec![
            import("portrait", image_file("selected.png", "image/png", bytes)),
            bind("portrait"),
            set("pages/home.dsn#home@geometry.size.width", text("invalid")),
        ],
    );
    assert_eq!(code(&response), "command-refused");
    assert_eq!(session.revision().as_deref(), Some(revision.as_str()));
    let inspected = call(&mut session, "inspect", Vec::new());
    assert_eq!(result(&inspected).get("files"), Some(&before));
    // A valid retry exercises import; a build that merely refuses every
    // add-asset cannot satisfy this regression.
    let accepted = edit(
        &mut session,
        "apply",
        vec![import("portrait", image_file("selected.png", "image/png", bytes)), bind("portrait")],
    );
    result(&accepted);
}

#[test]
fn imported_asset_is_charged_to_scope_and_file_commands_replay_without_host_identity() {
    let bytes = include_bytes!("asset_import_fixtures/portrait.png");
    let mut limited = Session::new();
    result(&call(
        &mut limited,
        "open",
        vec![
            ("files", object(vec![("package.dsn", text(MANIFEST)), ("pages/home.dsn", text(PAGE))])),
            (
                "scope",
                object(vec![
                    ("mode", text("selection")),
                    ("roots", Json::Array(vec![text("pages/home.dsn#home")])),
                ]),
            ),
        ],
    ));
    let response = edit(
        &mut limited,
        "apply",
        vec![import("portrait", image_file("selected.png", "image/png", bytes)), bind("portrait")],
    );
    assert_eq!(code(&response), "out-of-scope");
    let mut source = Session::new();
    result(&open(&mut source, Vec::new()));
    let accepted = edit(
        &mut source,
        "apply",
        vec![import("portrait", image_file("selected.png", "image/png", bytes)), bind("portrait")],
    );
    let accepted = result(&accepted);
    let transaction = source.take_applied_transaction().unwrap().to_json().unwrap();
    assert!(transaction.to_text().contains("selected.png"));
    let mut replay = Session::new();
    result(&open(&mut replay, Vec::new()));
    let response = edit(
        &mut replay,
        "apply",
        match transaction.get("commands").unwrap() {
            Json::Array(commands) => commands.clone(),
            _ => panic!("commands"),
        },
    );
    assert_eq!(result(&response).get("files"), accepted.get("files"));
}

#[test]
fn image_import_rejects_corrupt_bytes_case_collisions_and_duplicate_density_without_mutation() {
    let bytes = include_bytes!("asset_import_fixtures/portrait.png");
    let mut session = Session::new();
    result(&open(&mut session, Vec::new()));
    result(&edit(
        &mut session,
        "apply",
        vec![import("portrait", image_file("selected.png", "image/png", bytes)), bind("portrait")],
    ));
    let revision = session.revision().unwrap();
    let mut corrupt = bytes.to_vec();
    corrupt[40] ^= 1;
    for command in [
        import("broken", image_file("broken.png", "image/png", &corrupt)),
        import("Portrait", image_file("selected.png", "image/png", bytes)),
        import("portrait", image_file("selected.png", "image/png", bytes)),
    ] {
        let refused = edit(&mut session, "apply", vec![command]);
        assert_eq!(code(&refused), "command-refused");
        assert_eq!(session.revision().as_deref(), Some(revision.as_str()));
    }
    assert_eq!(session.change_set_files().unwrap().files["assets/images/portrait.png"], bytes);
}
