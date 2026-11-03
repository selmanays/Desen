//! Real media response and transaction rollback, without replacing the owner.
use super::*;
use crate::runtime::tests::{Harness, package, record};
use crate::runtime::{LaunchOptions, NoHost, Runtime, TaskKind};
use desen_frame::{DataPart, DataReply, ReplyValue, Request};

fn launch_media(time: &str) -> Harness {
    let source = format!(
        "thing s\n  state.local: {{ $seek = 100ms, $zero = 0, $volume = 0.5 }}\n  \
         interaction.pointer.click: set $volume = 0.75\n  \
         content.video.source: \"https://media.example.test/video.mp4\"\n  \
         content.video.time: {time}\n  content.video.muted: true\n  \
         content.video.volume: $volume\n  \
         state.derived: {{ $status = self.content.video.status, $duration = self.content.video.duration, $natural = self.content.video.natural-size }}\n"
    );
    let package = package("s", &[("screens/s.dsn", &source)]);
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_bindings(
        &package,
        Some(br#"{"desen":1,"package":"test/app","media":["https://media.example.test"]}"#),
    );
    let mut host: Box<dyn crate::runtime::Host> = Box::new(NoHost);
    let time = 1000.0;
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, time));
    Harness { rt, host, time, launched }
}

#[test]
fn recorded_media_facts_survive_real_transaction_rollback_but_two_way_state_does_not() {
    let mut h = launch_media("$seek");
    let thing = h.find("screens/s.dsn#s");
    let opens: Vec<_> = h
        .launched
        .effects
        .iter()
        .filter_map(|effect| match effect {
            crate::runtime::world::Effect::Request(Request::MediaOpen(open)) => Some(open.id),
            _ => None,
        })
        .collect();
    assert_eq!(opens.len(), 1, "the real mounted media entry must have opened");
    let id = opens[0];
    assert_eq!(h.state(thing, "natural"), Value::None);
    assert_eq!(h.state(thing, "seek"), Value::Duration(100.0));
    h.time += 16.0;
    h.rt.begin_task(&mut *h.host, TaskKind::Data, h.time);
    {
        let mut cx = crate::runtime::scope::Cx { w: &mut h.rt.w, host: &mut *h.host };
        crate::runtime::requests::data(
            &mut cx,
            &mut h.rt.g,
            &DataReply {
                request: id,
                part: DataPart::Update {
                    value: ReplyValue::Record(vec![
                        ("status".into(), ReplyValue::Text("ready".into())),
                        ("time".into(), ReplyValue::Number(750.0)),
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
            },
        );
    }
    assert_eq!(
        h.state(thing, "status"),
        Value::symbol("ready"),
        "the actual recorded response reached the mounted native readout owner"
    );
    assert_eq!(
        h.state(thing, "natural"),
        record(&[("width", Value::Number(6.0)), ("height", Value::Number(4.0))])
    );
    assert_eq!(
        h.state(thing, "seek"),
        Value::Duration(750.0),
        "the actual response performed the underlying transactional two-way write"
    );
    {
        let mut cx = crate::runtime::scope::Cx { w: &mut h.rt.w, host: &mut *h.host };
        let txn = cx.w.txn.take().expect("begin_task opened the actual transaction");
        h.rt.g.rollback_savepoint();
        rollback(&mut cx, &mut h.rt.g, txn);
    }
    let rolled_back = h.rt.end_task(&mut *h.host);
    assert_eq!(
        h.state(thing, "seek"),
        Value::Duration(100.0),
        "L07 section4.2: the underlying two-way state write must roll back"
    );
    assert_eq!(
        h.state(thing, "natural"),
        record(&[("width", Value::Number(6.0)), ("height", Value::Number(4.0))]),
        "the same decoder's observed physical dimensions must remain available"
    );
    assert_eq!(h.state(thing, "status"), Value::symbol("ready"));
    assert_eq!(h.state(thing, "duration"), Value::Duration(5000.0));
    assert!(
        !rolled_back.effects.iter().any(|effect| matches!(effect,
            crate::runtime::world::Effect::Request(Request::MediaUpdate { settings, .. })
                if settings.time.is_some()
        )),
        "rollback must not turn an old desired time into an echo seek"
    );
    let (_, changed) = h.click(thing);
    assert_eq!(
        h.state(thing, "status"),
        Value::symbol("ready"),
        "a later control update must not restore a pre-response loading fact"
    );
    assert_eq!(
        h.state(thing, "natural"),
        record(&[("width", Value::Number(6.0)), ("height", Value::Number(4.0))])
    );
    assert!(!changed.effects.iter().any(|effect| matches!(effect,
        crate::runtime::world::Effect::Request(Request::MediaUpdate { settings, .. })
            if settings.time.is_some()
    )));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn the_actual_media_consumer_reports_a_failed_dynamic_time_expression() {
    let mut h = launch_media("100ms / $zero");
    let diagnostics = h.diagnostics();
    assert!(
        !diagnostics.is_empty(),
        "a failed consumed time expression must not silently become the schema default"
    );
}
