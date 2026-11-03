//! Original ME3/ME5 source generation and actual handler rollback.
use super::*;

fn open_with_handler(handler: &str) -> (Engine, TickOutput) {
    let source = SOURCE
        .replace("  state.local:", &format!("{handler}\n  state.local:"))
        .replace("$mounted = true }", "$mounted = true, $zero = 0 }");
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/media\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: media\n"
                    .to_vec(),
        },
        Entry { path: "pages/media.dsn".into(), bytes: source.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load {
            archive,
            hash: None,
            bindings: Some(
                br#"{"desen":1,"package":"test/media","media":["https://media.example.test"]}"#.to_vec(),
            ),
        }),
    }) else {
        panic!("load")
    };
    assert!(loaded.ok && loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: default_environment(),
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    });
    let first = tick(&mut engine, 3.0);
    (engine, first)
}

#[test]
fn a_new_media_source_does_not_inherit_the_previous_decoders_echo_seek() {
    let (mut engine, first) = open_with_handler("");
    let old = media_open(&first).id;
    response(&mut engine, 4.0, old, "ready", 750.0);
    tick(&mut engine, 5.0);
    assert_eq!(engine.state("screens/media.dsn#media", "seek"), Some(Value::Duration(750.0)));
    key(&mut engine, 6.0, "c");
    let changed = tick(&mut engine, 7.0);
    let new = media_open(&changed);
    assert_ne!(new.id, old);
    assert_eq!(new.source, MediaSource::Url(NEXT.into()));
    assert_eq!(
        new.settings.time, None,
        "ME3: old recorded position is not an authored seek into a new source"
    );
}

#[test]
fn an_explicit_seek_in_the_source_change_task_takes_priority_over_echo_suppression() {
    let (mut engine, first) = open_with_handler(
        "  interaction.keyboard.key(\"r\"): [set $source = \"https://media.example.test/next.mp4\", set $seek = $seek]",
    );
    let old = media_open(&first).id;
    response(&mut engine, 4.0, old, "ready", 750.0);
    tick(&mut engine, 5.0);
    key(&mut engine, 6.0, "r");
    let changed = tick(&mut engine, 7.0);
    let new = media_open(&changed);
    assert_ne!(new.id, old);
    assert_eq!(new.source, MediaSource::Url(NEXT.into()));
    assert_eq!(
        new.settings.time,
        Some(750.0),
        "ME5: the real equal-value write in this task explicitly selects the new position"
    );
}

#[test]
fn a_failed_handler_discards_its_equal_value_seek_intent() {
    let (mut engine, first) =
        open_with_handler("  interaction.keyboard.key(\"f\"): [set $seek = $seek, set $seek = 1ms / $zero]");
    let id = media_open(&first).id;
    response(&mut engine, 4.0, id, "ready", 750.0);
    tick(&mut engine, 5.0);
    key(&mut engine, 6.0, "f");
    let Reply::Tick(out) = engine.send(Message { t: 7.0, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(
        out.diagnostics.iter().any(|diagnostic| diagnostic.code == "R7004"),
        "the real dynamic division must fail the handler: {:?}",
        out.diagnostics
    );
    assert_eq!(engine.state("screens/media.dsn#media", "seek"), Some(Value::Duration(750.0)));
    assert!(
        !out.requests.iter().any(|request| matches!(
            request, Request::MediaUpdate { settings, .. } if settings.time.is_some()
        )),
        "L07 section4.3: a rolled-back write cannot leave a seek intent"
    );
}
