//! Existing Engine/Frame API regression ingress for real file.image values.
use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply, default_environment};
use crate::value::Value;
use desen_frame::{
    ClipboardCommand, ClipboardInput, File, Frame, Input, InputKind, KeyInput, KeyPhase, Launch, Load,
    Message, MessageBody, Modifiers, Resource, TickOutput, Viewport,
};
const ROOT: &str = "screens/app.dsn#app";
const SOURCE: &str = "page app\n\nthing app\n  structure.screen: true\n  geometry.size: 16\n  state.local: { $picked: file?, $image: image? }\n  state.history: { $image }\n  state.derived: { $typed = match $image { image: true, _: false }, $status = self.content.image.status, $natural = self.content.image.natural-size }\n  content.image: $image\n  appearance.fill.image: $image\n  manipulation.clipboard.paste: [let $file = event.files[0], match $file { file: [set $picked = $file, set $image = $file.image], _: [] }]\n  interaction.keyboard.key(\"F1\"): set $picked = none\n  interaction.keyboard.key(\"F2\"): set $image = none\n  interaction.keyboard.key(\"F3\"): undo $image\n";
fn tick(engine: &mut Engine, t: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    *out
}
fn launch() -> Engine {
    launch_with_storage(vec![]).0
}
fn launch_with_storage(storage: Vec<([u8; 32], Vec<u8>)>) -> (Engine, TickOutput) {
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry {
            path: "pages/app.dsn".into(),
            bytes: SOURCE
                .replace(
                    "  state.history:",
                    "  state.persistence: { $image key \"picture\" }\n  state.history:",
                )
                .into_bytes(),
        },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load")
    };
    assert!(load.ok, "{:#?}", load.diagnostics);
    let mut environment = default_environment();
    environment.viewport = Viewport { width: 16.0, height: 16.0, safe_area: environment.viewport.safe_area };
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch { seed: 7, environment, storage, deep_link: None, cursors: vec![] }),
    });
    let out = tick(&mut engine, 3.0);
    (engine, out)
}
fn paste(engine: &mut Engine, t: f64, file: File) -> TickOutput {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id: t as u64,
            kind: InputKind::Clipboard(ClipboardInput {
                command: ClipboardCommand::Paste,
                text: None,
                files: vec![file],
            }),
        }),
    });
    tick(engine, t + 1.0)
}
fn key(engine: &mut Engine, t: f64, key: &str) -> TickOutput {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id: t as u64,
            kind: InputKind::Key(KeyInput {
                kind: KeyPhase::Down,
                key: key.into(),
                physical: key.into(),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }),
        }),
    });
    tick(engine, t + 1.0)
}
fn file(reference: u64, name: &str, mime: &str, bytes: Option<&[u8]>, size: u64) -> File {
    File { reference, name: name.into(), mime_type: mime.into(), size, bytes: bytes.map(<[u8]>::to_vec) }
}
fn images(frame: &Frame) -> Vec<&desen_frame::ImageResource> {
    frame
        .resources
        .add
        .iter()
        .filter_map(|r| match r {
            Resource::Image(i) => Some(i),
            _ => None,
        })
        .collect()
}
#[test]
fn file_image_is_typed_and_content_and_fill_share_actual_decoded_pixels() {
    for (name, mime, bytes, width, height, gray) in
        [("paste.png", "image/png", PNG, 1, 1, 0), ("paste.jpg", "image/jpeg", JPEG, 13, 11, 128)]
    {
        let mut engine = launch();
        let out = paste(&mut engine, 4.0, file(71, name, mime, Some(bytes), bytes.len() as u64));
        assert_eq!(engine.state(ROOT, "typed"), Some(Value::Boolean(true)));
        assert_eq!(engine.state(ROOT, "status"), Some(Value::symbol("ready")));
        assert_eq!(
            engine.state(ROOT, "natural"),
            Some(Value::record(
                [
                    ("width".into(), Value::Number(f64::from(width))),
                    ("height".into(), Value::Number(f64::from(height)))
                ]
                .into_iter()
                .collect()
            ))
        );
        let decoded = images(out.frame.as_ref().expect("converted image paints"));
        assert_eq!(decoded.len(), 1, "both source uses share one Frame resource");
        assert_eq!((decoded[0].width, decoded[0].height), (width, height));
        assert_eq!(decoded[0].pixels, [gray, gray, gray, 255].repeat((width * height) as usize));
        let Some(Value::File(picked)) = engine.state(ROOT, "picked") else { panic!("actual source file") };
        assert_eq!((picked.name(), picked.mime_type(), picked.size()), (name, mime, bytes.len() as u64));
        assert_eq!(picked.bytes(), Some(bytes));
    }
}
#[test]
fn file_image_and_history_keep_real_pixels_after_the_original_file_state_clears() {
    let mut engine = launch();
    let shown = paste(&mut engine, 4.0, file(72, "drawing.png", "image/png", Some(PNG), PNG.len() as u64));
    let id = images(shown.frame.as_ref().unwrap())[0].id;
    drop(shown);
    let saved = engine.state(ROOT, "image").expect("converted image value");
    assert_ne!(saved, Value::None);
    let cleared_file = key(&mut engine, 6.0, "F1");
    assert_eq!(engine.state(ROOT, "picked"), Some(Value::None));
    assert_eq!(engine.state(ROOT, "image"), Some(saved.clone()));
    assert!(cleared_file.frame.as_ref().is_none_or(|f| !f.resources.remove.contains(&id)));
    let cleared_image = key(&mut engine, 8.0, "F2");
    assert_eq!(engine.state(ROOT, "image"), Some(Value::None));
    assert!(cleared_image.frame.as_ref().unwrap().resources.remove.contains(&id));
    let restored = key(&mut engine, 10.0, "F3");
    assert_eq!(engine.state(ROOT, "image"), Some(saved));
    let decoded = images(restored.frame.as_ref().unwrap());
    assert_eq!(decoded.len(), 1);
    assert_eq!(decoded[0].pixels, [0, 0, 0, 255]);
}
#[test]
fn malformed_and_metadata_only_files_produce_none_without_invented_bytes_or_requests() {
    let mut engine = launch();
    for (time, reference, bytes, size) in
        [(4.0, 81, Some(b"\x89PNG\r\n\x1a\nrest".as_slice()), 12), (6.0, 82, None, 4096)]
    {
        let out = paste(&mut engine, time, file(reference, "unavailable.png", "image/png", bytes, size));
        assert_eq!(engine.state(ROOT, "image"), Some(Value::None));
        assert_eq!(engine.state(ROOT, "typed"), Some(Value::Boolean(false)));
        assert!(
            out.requests.iter().all(|q| !matches!(q, desen_frame::Request::ImageFetch { .. })),
            "file decoding never invents a URL"
        );
        let Some(Value::File(picked)) = engine.state(ROOT, "picked") else {
            panic!("actual source metadata")
        };
        assert_eq!(picked.bytes(), bytes);
        assert_eq!(picked.size(), size);
    }
}
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 58,
    126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0,
    0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const JPEG: &[u8] = &[
    255, 216, 255, 219, 0, 67, 0, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
    8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
    8, 8, 8, 8, 255, 192, 0, 17, 8, 0, 11, 0, 13, 3, 1, 17, 0, 2, 17, 0, 3, 17, 0, 255, 196, 0, 38, 0, 1, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255,
    218, 0, 12, 3, 1, 0, 2, 0, 3, 0, 0, 63, 0, 0, 0, 0, 255, 217,
];

#[test]
fn file_derived_images_compare_by_original_content_across_real_file_identities() {
    let mut engine = launch();
    paste(&mut engine, 4.0, file(201, "first.png", "image/png", Some(PNG), PNG.len() as u64));
    let first = engine.state(ROOT, "image").unwrap();
    assert_ne!(first, Value::None);
    paste(
        &mut engine,
        6.0,
        file(202, "renamed.dat", "application/octet-stream", Some(PNG), PNG.len() as u64),
    );
    assert_eq!(
        engine.state(ROOT, "image"),
        Some(first.clone()),
        "file identity, name and MIME do not replace actual image content equality"
    );
    paste(&mut engine, 8.0, file(203, "first.png", "image/png", Some(JPEG), JPEG.len() as u64));
    assert_ne!(
        engine.state(ROOT, "image"),
        Some(first),
        "equal file metadata cannot equate different real content"
    );
}
#[test]
fn actual_storage_write_reopens_original_png_and_jpeg_without_a_file_or_asset_name() {
    for (name, mime, bytes, width, height, gray) in
        [("saved.png", "image/png", PNG, 1, 1, 0), ("saved.jpg", "image/jpeg", JPEG, 13, 11, 128)]
    {
        let mut engine = launch();
        let out = paste(&mut engine, 4.0, file(211, name, mime, Some(bytes), bytes.len() as u64));
        let saved = engine.state(ROOT, "image").unwrap();
        assert_ne!(saved, Value::None);
        let storage: Vec<_> = out
            .requests
            .into_iter()
            .filter_map(|request| match request {
                desen_frame::Request::StorageWrite { key, value } => Some((key, value)),
                _ => None,
            })
            .collect();
        assert_eq!(storage.len(), 1, "real persistence emits one owned storage write");
        let text = std::str::from_utf8(&storage[0].1).unwrap();
        assert_eq!(
            text,
            format!("{{\"desen\":1,\"v\":{{\"image\":\"{}\"}}}}", crate::base::base64::encode(bytes))
        );
        drop(engine);
        let (mut reopened, out) = launch_with_storage(storage);
        assert_eq!(reopened.state(ROOT, "picked"), Some(Value::None));
        assert_eq!(reopened.state(ROOT, "image"), Some(saved));
        assert_eq!(reopened.state(ROOT, "typed"), Some(Value::Boolean(true)));
        assert_eq!(reopened.state(ROOT, "status"), Some(Value::symbol("ready")));
        let decoded = images(out.frame.as_ref().expect("restored image paints"));
        assert_eq!(decoded.len(), 1);
        assert_eq!((decoded[0].width, decoded[0].height), (width, height));
        assert_eq!(decoded[0].pixels, [gray, gray, gray, 255].repeat((width * height) as usize));
    }
}
#[test]
fn corrupted_persisted_image_uses_existing_r7009_default_path() {
    let address = crate::runtime::persist::address("test", "images", "picture", &[]);
    let valid =
        format!("{{\"desen\":1,\"v\":{{\"image\":\"{}\"}}}}", crate::base::base64::encode(PNG)).into_bytes();
    let (mut restored, _) = launch_with_storage(vec![(address, valid)]);
    assert_ne!(
        restored.state(ROOT, "image"),
        Some(Value::None),
        "valid original encoded content must restore before checking corruption"
    );
    let mut bad = PNG.to_vec();
    bad[29] ^= 1;
    let blob =
        format!("{{\"desen\":1,\"v\":{{\"image\":\"{}\"}}}}", crate::base::base64::encode(&bad)).into_bytes();
    // Inspect the real launch tick directly: the ordinary restore diagnostic
    // is expected here, whereas valid launch/paste helpers require no errors.
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry {
            path: "pages/app.dsn".into(),
            bytes: SOURCE
                .replace(
                    "  state.history:",
                    "  state.persistence: { $image key \"picture\" }\n  state.history:",
                )
                .into_bytes(),
        },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load")
    };
    assert!(load.ok);
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: default_environment(),
            storage: vec![(address, blob)],
            deep_link: None,
            cursors: vec![],
        }),
    });
    let Reply::Tick(out) = engine.send(Message { t: 3.0, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(out.diagnostics.iter().any(|d| d.code == "R7009"), "{:#?}", out.diagnostics);
    assert_eq!(engine.state(ROOT, "image"), Some(Value::None));
}

#[test]
fn key_paste_carries_real_files_and_reuses_the_same_shell_grant_as_clipboard_input() {
    let mut engine = launch();
    let source = file(301, "key.png", "image/png", Some(PNG), PNG.len() as u64);
    engine.send(Message {
        t: 4.0,
        body: MessageBody::Input(Input {
            id: 301,
            kind: InputKind::Key(KeyInput {
                kind: KeyPhase::Down,
                key: "v".into(),
                physical: "KeyV".into(),
                text: None,
                repeat: false,
                modifiers: Modifiers { ctrl: true, ..Modifiers::default() },
                clipboard: Some(desen_frame::PastedContent { text: None, files: vec![source.clone()] }),
            }),
        }),
    });
    let out = tick(&mut engine, 5.0);
    let Some(Value::File(first)) = engine.state(ROOT, "picked") else { panic!("actual key paste file") };
    assert_eq!(first.shell_reference(), Some(301));
    assert_eq!((first.name(), first.mime_type(), first.size()), ("key.png", "image/png", PNG.len() as u64));
    assert_eq!(first.bytes(), Some(PNG));
    assert_eq!(engine.state(ROOT, "typed"), Some(Value::Boolean(true)));
    let decoded = images(out.frame.as_ref().expect("the key's actual image paints"));
    assert_eq!(decoded.len(), 1);
    assert_eq!(decoded[0].pixels, [0, 0, 0, 255]);
    paste(&mut engine, 6.0, source);
    let Some(Value::File(second)) = engine.state(ROOT, "picked") else { panic!("actual clipboard file") };
    assert!(crate::value::FileRef::ptr_eq(&first, &second), "both input paths share the real grant ledger");
}

#[test]
fn a_changed_live_shell_file_reference_is_rejected_before_paste_dispatch() {
    let mut engine = launch();
    paste(&mut engine, 4.0, file(302, "one.png", "image/png", Some(PNG), PNG.len() as u64));
    let Some(Value::File(first)) = engine.state(ROOT, "picked") else { panic!("first actual file") };
    let image = engine.state(ROOT, "image");
    engine.send(Message {
        t: 6.0,
        body: MessageBody::Input(Input {
            id: 302,
            kind: InputKind::Clipboard(ClipboardInput {
                command: ClipboardCommand::Paste,
                text: None,
                files: vec![file(302, "changed.jpg", "image/jpeg", Some(JPEG), JPEG.len() as u64)],
            }),
        }),
    });
    let Reply::Tick(out) = engine.send(Message { t: 7.0, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(out.diagnostics.iter().any(|diagnostic| diagnostic.code == "R7303"), "{:#?}", out.diagnostics);
    let Some(Value::File(retained)) = engine.state(ROOT, "picked") else { panic!("retained original file") };
    assert!(crate::value::FileRef::ptr_eq(&first, &retained));
    assert_eq!(retained.bytes(), Some(PNG));
    assert_eq!(engine.state(ROOT, "image"), image);
}
