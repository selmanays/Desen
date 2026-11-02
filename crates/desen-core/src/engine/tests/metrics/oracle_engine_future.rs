//! Actual Engine pending-input future witness. BASE uses the explicitly
//! tagged legacy Runtime-only adapter; it is not old-Git full-Engine RED.
use super::*;

#[test]
fn engine_observation_distinguishes_pending_input_futures() {
    use crate::base::archive::{Archive, Entry};
    const ROOT: &str = "screens/home.dsn#home";
    const SOURCE: &str = r#"page home
thing home
  structure.screen: true
  geometry.size: 100
  state.local: { $seen: number = 0 }
  interaction.keyboard.key("g"): set $seen = 1
  interaction.keyboard.key("h"): set $seen = 2
"#;
    let files = vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/oracle\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: home\n"
                    .to_vec(),
        },
        Entry { path: "pages/home.dsn".into(), bytes: SOURCE.as_bytes().to_vec() },
    ];
    let archive = Archive::from_entries(files).expect("actual archive").to_bytes();
    let mut engines = [Engine::new(), Engine::new()];
    for engine in &mut engines {
        let Reply::Load(loaded) = engine.send(Message {
            t: 1.0,
            body: MessageBody::Load(Load { archive: archive.clone(), hash: None, bindings: None }),
        }) else {
            panic!("actual Load reply")
        };
        assert!(loaded.ok, "{:?}", loaded.diagnostics);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        engine.send(launch(2.0, 100.0, 100.0));
        for t in [3.0, 19.0] {
            let out = tick(engine, t);
            assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        }
        assert_eq!(engine.state(ROOT, "seen"), Some(Value::Number(0.0)));
    }
    for (engine, name) in engines.iter_mut().zip(["g", "h"]) {
        // These are genuine pending messages, not direct edits of Stream.
        assert_eq!(engine.send(key(27.0, 1, name, false)), Reply::None);
    }
    let observations: Vec<_> = engines
        .iter()
        .map(|engine| {
            let observed = engine.oracle_observation();
            assert_eq!(observed, engine.oracle_observation());
            observed
        })
        .collect();
    // Prove the actual pending futures before reaching the deliberately
    // failing completeness assertion. No new method, fake field or seam.
    let mut future = Vec::new();
    for engine in &mut engines {
        let out = tick(engine, 35.0);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        future.push(engine.state(ROOT, "seen"));
    }
    assert_eq!(future, [Some(Value::Number(1.0)), Some(Value::Number(2.0))]);
    assert_ne!(
        observations[0], observations[1],
        "the Engine observer equated different pending input futures"
    );
}

#[test]
fn engine_observation_distinguishes_text_undo_futures_with_the_same_current_value() {
    use crate::base::archive::{Archive, Entry};
    const ROOT: &str = "screens/home.dsn#home";
    const SOURCE: &str = r#"page home
thing home
  structure.screen: true
  geometry.size: 100
  state.local: { $value: text = "" }
  state.derived: { $seen = @edit.input.value }
  thing edit
    geometry.size: 80
    input.type: line
    input.value: $value
    accessibility.label: "Edit"
"#;
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/oracle\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: home\n"
                    .to_vec(),
        },
        Entry { path: "pages/home.dsn".into(), bytes: SOURCE.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engines = [Engine::new(), Engine::new()];
    for engine in &mut engines {
        let Reply::Load(loaded) = engine.send(Message {
            t: 1.0,
            body: MessageBody::Load(Load { archive: archive.clone(), hash: None, bindings: None }),
        }) else {
            panic!("actual load")
        };
        assert!(loaded.ok, "{:?}", loaded.diagnostics);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        engine.send(launch(2.0, 100.0, 100.0));
        tick(engine, 3.0);
        engine.send(press(4.0, 1, PointerPhase::Down, 10.0, 10.0));
        engine.send(press(5.0, 2, PointerPhase::Up, 10.0, 10.0));
        tick(engine, 6.0);
    }
    for (engine, letter) in engines.iter_mut().zip(["a", "b"]) {
        engine.send(Message {
            t: 7.0,
            body: MessageBody::Input(Input {
                id: 3,
                kind: InputKind::Text(desen_frame::TextEvent::Insert { text: letter.into() }),
            }),
        });
        tick(engine, 8.0);
        // Select All terminates typing merge through the actual model. Replacing
        // that real range retains a distinct own-undo before value.
        engine.send(Message {
            t: 9.0,
            body: MessageBody::Input(Input { id: 4, kind: InputKind::SelectAll { token: None } }),
        });
        tick(engine, 10.0);
        engine.send(Message {
            t: 11.0,
            body: MessageBody::Input(Input {
                id: 5,
                kind: InputKind::Text(desen_frame::TextEvent::Insert { text: String::new() }),
            }),
        });
        let out = tick(engine, 12.0);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(engine.state(ROOT, "seen"), Some(Value::text("")));
    }
    let snapshots: Vec<_> = engines.iter().map(Engine::oracle_observation).collect();
    let mut future = Vec::new();
    for engine in &mut engines {
        let mut undo = key(13.0, 6, "z", false);
        let MessageBody::Input(Input { kind: InputKind::Key(input), .. }) = &mut undo.body else {
            unreachable!()
        };
        input.modifiers.ctrl = true;
        engine.send(undo);
        let out = tick(engine, 14.0);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        future.push(engine.state(ROOT, "seen"));
    }
    assert_eq!(
        future,
        [Some(Value::text("a")), Some(Value::text("b"))],
        "actual native own Undo must expose the different retained before values"
    );
    assert_ne!(
        snapshots[0], snapshots[1],
        "same current text must not hide different native TextInput undo futures"
    );
}

#[test]
fn engine_observation_distinguishes_pending_prelaunch_input_results() {
    let mut engines = [Engine::new(), Engine::new()];
    let mut observations = Vec::new();
    for (engine, id) in engines.iter_mut().zip([11, 22]) {
        // A real input before Load/Launch is ignored as input, but its
        // unconsumed result is still owed to the shell's next Tick.
        assert_eq!(engine.send(key(1.0, id, "g", false)), Reply::None);
        let observed = engine.oracle_observation();
        assert_eq!(observed, engine.oracle_observation(), "inspection changed pending output");
        observations.push(observed);
    }
    let mut delivered = Vec::new();
    for engine in &mut engines {
        let out = tick(engine, 2.0);
        assert_eq!(out.inputs.len(), 1);
        let result = &out.inputs[0];
        assert!(!result.consumed && !result.text_input && !result.native_drag_ready);
        delivered.push(result.id);
    }
    assert_eq!(delivered, [11, 22], "the actual next Tick must expose both owed input results");
    assert_ne!(
        observations[0], observations[1],
        "the Engine observer equated distinct pending shell-output futures"
    );
}
