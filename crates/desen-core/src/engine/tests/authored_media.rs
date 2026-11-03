//! Authored ME1–ME6 requests and readouts through the actual Engine protocol.
use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply, default_environment};
use crate::value::Value;
use desen_frame::{
    DataPart, DataReply, Input, InputKind, KeyInput, KeyPhase, Launch, Load, MediaKind, MediaOpen,
    MediaSource, Message, MessageBody, Modifiers, ReplyValue, Request, Resource, TickOutput,
};

const MOVIE: &str = "screens/media.dsn#media/movie";
const URL: &str = "https://media.example.test/first.mp4";
const NEXT: &str = "https://media.example.test/next.mp4";
const SOURCE: &str = r#"page media

thing media
  structure.screen: true
  geometry.size: 64
  state.local: { $source: text? = "https://media.example.test/first.mp4", $play = false, $seek = 100ms, $visible = true, $mounted = true }
  interaction.keyboard.key("p"): set $play = not $play
  interaction.keyboard.key("s"): set $seek = 2s
  interaction.keyboard.key("c"): set $source = "https://media.example.test/next.mp4"
  interaction.keyboard.key("h"): set $visible = not $visible
  interaction.keyboard.key("x"): set $mounted = false

  thing movie
    existence.mounted: $mounted
    existence.visible: $visible
    geometry.size: 32
    content.video.source: $source
    content.video.playing: $play
    content.video.time: $seek
    content.video.muted: true
    content.video.volume: 0.5
    state.derived: { $status = self.content.video.status, $duration = self.content.video.duration, $natural = self.content.video.natural-size }
"#;

fn tick(engine: &mut Engine, t: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    *out
}

fn open() -> (Engine, TickOutput) {
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/media\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: media\n"
                    .to_vec(),
        },
        Entry { path: "pages/media.dsn".into(), bytes: SOURCE.as_bytes().to_vec() },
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
    let out = tick(&mut engine, 3.0);
    (engine, out)
}

fn media_open(out: &TickOutput) -> &MediaOpen {
    let requests: Vec<_> = out
        .requests
        .iter()
        .filter_map(|q| match q {
            Request::MediaOpen(request) => Some(&**request),
            _ => None,
        })
        .collect();
    assert_eq!(requests.len(), 1, "one real request for an authored video: {:?}", out.requests);
    requests[0]
}

fn key(engine: &mut Engine, t: f64, value: &str) {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id: t as u64,
            kind: InputKind::Key(KeyInput {
                kind: KeyPhase::Down,
                key: value.into(),
                physical: format!("Key{}", value.to_uppercase()),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }),
        }),
    });
}

fn response(engine: &mut Engine, t: f64, id: u64, status: &str, time: f64) {
    engine.send(Message {
        t,
        body: MessageBody::Data(DataReply {
            request: id,
            part: DataPart::Update {
                value: ReplyValue::Record(vec![
                    ("status".into(), ReplyValue::Text(status.into())),
                    ("time".into(), ReplyValue::Number(time)),
                    ("duration".into(), ReplyValue::Number(5000.0)),
                    (
                        "natural-size".into(),
                        ReplyValue::Record(vec![
                            ("width".into(), ReplyValue::Number(6.0)),
                            ("height".into(), ReplyValue::Number(4.0)),
                        ]),
                    ),
                ]),
            },
        }),
    });
}

#[test]
fn authored_media_opens_once_with_real_source_and_controls() {
    let (mut engine, first) = open();
    let request = media_open(&first);
    assert_eq!(request.kind, MediaKind::Video);
    assert_eq!(request.source, MediaSource::Url(URL.into()));
    assert!(!request.settings.playing && request.settings.muted);
    assert_eq!(request.settings.time, Some(100.0));
    assert_eq!(request.settings.volume, 0.5);
    assert_eq!(engine.state(MOVIE, "status"), Some(Value::symbol("loading")));
    assert!(!tick(&mut engine, 4.0).requests.iter().any(|q| matches!(q, Request::MediaOpen(_))));
}

#[test]
fn authored_media_reply_updates_bind_and_paint_without_echo_seek() {
    let (mut engine, first) = open();
    let id = media_open(&first).id;
    response(&mut engine, 4.0, id, "ready", 750.0);
    let ready = tick(&mut engine, 5.0);
    assert_eq!(engine.state(MOVIE, "status"), Some(Value::symbol("ready")));
    assert_eq!(engine.state("screens/media.dsn#media", "seek"), Some(Value::Duration(750.0)));
    assert_eq!(engine.state(MOVIE, "duration"), Some(Value::Duration(5000.0)));
    let resources = &ready.frame.as_ref().expect("video readiness repaints the authored leaf").resources.add;
    assert!(
        resources
            .iter()
            .any(|r| matches!(r, Resource::Media(m) if m.id == id && m.width == 6 && m.height == 4))
    );
    assert!(
        !ready
            .requests
            .iter()
            .any(|q| matches!(q, Request::MediaUpdate { settings, .. } if settings.time.is_some()))
    );
    key(&mut engine, 6.0, "s");
    let seek = tick(&mut engine, 7.0);
    assert!(seek.requests.iter().any(|q| matches!(q, Request::MediaUpdate { id: actual, settings } if *actual == id && settings.time == Some(2000.0))));
}

#[test]
fn authored_media_visibility_source_generation_and_unmount_are_distinct() {
    let (mut engine, first) = open();
    let old = media_open(&first).id;
    key(&mut engine, 4.0, "h");
    let hidden = tick(&mut engine, 5.0);
    assert!(!hidden.requests.iter().any(|q| matches!(q, Request::MediaClose { .. })));
    key(&mut engine, 6.0, "c");
    let changed = tick(&mut engine, 7.0);
    let current = media_open(&changed);
    assert_ne!(current.id, old);
    assert_eq!(current.source, MediaSource::Url(NEXT.into()));
    assert!(changed.requests.iter().any(|q| matches!(q, Request::MediaClose { id } if *id == old)));
    let id = current.id;
    response(&mut engine, 8.0, old, "ended", 5000.0);
    tick(&mut engine, 9.0);
    assert_eq!(engine.state(MOVIE, "status"), Some(Value::symbol("loading")));
    key(&mut engine, 10.0, "x");
    let closed = tick(&mut engine, 11.0);
    assert!(closed.requests.iter().any(|q| matches!(q, Request::MediaClose { id: actual } if *actual == id)));
    response(&mut engine, 12.0, id, "ready", 0.0);
    assert!(tick(&mut engine, 13.0).requests.is_empty());
}

#[test]
fn authored_media_an_explicit_same_value_lvalue_write_still_seeks() {
    let (mut engine, first) = open();
    let id = media_open(&first).id;
    response(&mut engine, 4.0, id, "ready", 750.0);
    let synced = tick(&mut engine, 5.0);
    assert_eq!(engine.state("screens/media.dsn#media", "seek"), Some(Value::Duration(750.0)));
    assert!(
        !synced.requests.iter().any(|q| matches!(
            q, Request::MediaUpdate { settings, .. } if settings.time.is_some()
        )),
        "recorded shell time must not echo as an authored seek"
    );
    key(&mut engine, 6.0, "s");
    let changed = tick(&mut engine, 7.0);
    assert!(
        changed.requests.iter().any(|q| matches!(
            q, Request::MediaUpdate { id: actual, settings }
                if *actual == id && settings.time == Some(2000.0)
        )),
        "the actual first authored seek must reach the same media owner"
    );
    key(&mut engine, 8.0, "s");
    let repeated = tick(&mut engine, 9.0);
    assert!(
        repeated.requests.iter().any(|q| matches!(
            q, Request::MediaUpdate { id: actual, settings }
                if *actual == id && settings.time == Some(2000.0)
        )),
        "ME5: an explicit write seeks even when the stored lvalue value is equal"
    );
    assert!(!repeated.requests.iter().any(|q| matches!(q, Request::MediaOpen(_))));
}

#[path = "authored_media/corners.rs"]
mod corners;
