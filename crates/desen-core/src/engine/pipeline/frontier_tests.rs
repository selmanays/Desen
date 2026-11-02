//! Public Engine trace + actual Pipeline work. No new Layout API in BASE.
use super::*;
use crate::base::archive::{Archive, Entry as ArchiveEntry};
use crate::engine::{Engine, Reply};
use desen_frame::{Input, InputKind, KeyInput, KeyPhase, Load, Message, MessageBody, Modifiers};

fn reference<T>(full: bool, f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            FORCE_FULL_FRONTIER.with(|v| v.set(self.0));
        }
    }
    let old = FORCE_FULL_FRONTIER.with(|v| v.replace(full));
    let _restore = Restore(old);
    f()
}

fn archive(rows: usize, nested: bool) -> Vec<u8> {
    let body = if nested {
        "      thing icon\n        geometry.size: 8\n        appearance.fill.color: #FF9900\n\n      thing label\n        content.text.value: \"item {$entry}\"\n"
    } else {
        ""
    };
    let source = format!(
        r#"thing home
  geometry.size.width: 300
  geometry.size.height: 200
  state.local: {{ $offset = 0, $enabled = true, $large = false }}
  interaction.keyboard.key("F2"): set $offset = $offset + 2
  interaction.keyboard.key("F3"): set $enabled = not $enabled
  interaction.keyboard.key("F4"): set $large = not $large

  thing rows
    geometry.size.width: fill
    geometry.size.height: fill
    scroll.scrollable: true
    scroll.offset: {{ x: 0, y: $offset }}

    thing row
      structure.each: range({rows}) as $entry
      geometry.size.width: fill
      geometry.size.height: $entry == 2 ? ($large ? 25 : 20) : 20
      existence.enabled: $entry == 2 ? $enabled : true
      appearance.fill.color: #3366FF
      accessibility.label: "Row"
{body}"#
    );
    Archive::from_entries(vec![
        ArchiveEntry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/frontier\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n"
                    .to_vec(),
        },
        ArchiveEntry { path: "screens/home.dsn".into(), bytes: source.into_bytes() },
    ])
    .expect("actual authored archive")
    .to_bytes()
}

fn key(t: f64, id: u64, name: &str, phase: KeyPhase) -> Message {
    Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Key(KeyInput {
                kind: phase,
                key: name.into(),
                physical: name.into(),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }),
        }),
    }
}

fn pair(engines: &mut [Engine; 2], message: Message) -> Reply {
    let a = reference(false, || engines[0].send(message.clone()));
    let b = reference(true, || engines[1].send(message));
    assert_eq!(a, b, "full owner reference output drift");
    assert_eq!(
        engines[0].oracle_observation(),
        engines[1].oracle_observation(),
        "source/uid/watch/timer/history/Input future drift"
    );
    if let Reply::Tick(out) = &a {
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let ids: Vec<_> = engines[0].pipeline().things().collect();
        assert_eq!(ids, engines[1].pipeline().things().collect::<Vec<_>>());
        for id in ids {
            assert_eq!(engines[0].bounds(id), engines[1].bounds(id), "actual geometry drift at {id}");
        }
    }
    a
}

#[derive(Debug, Default)]
struct Work {
    target: [usize; 8],
    rows: usize,
    paint: [usize; 4],
}
fn clear_work() {
    let _ = take_frontier_work();
    let _ = Pipeline::take_row_reads();
    let _ = take_paint_order_work();
}
fn one_step(engine: &mut Engine, full: bool, message: Message) -> (Reply, Work) {
    clear_work();
    let reply = reference(full, || engine.send(message));
    let work = Work {
        target: take_frontier_work(),
        rows: Pipeline::take_row_reads(),
        paint: take_paint_order_work(),
    };
    (reply, work)
}

#[test]
fn actual_scroll_frontiers_keep_full_reference_output_without_scanning_dormant_rows() {
    for nested in [false, true] {
        let mut costs = Vec::new();
        let mut total_costs = Vec::new();
        for rows in [32usize, 128, 512] {
            let bytes = archive(rows, nested);
            let mut engines = [Engine::new(), Engine::new()];
            engines[1].pipeline.layout = Layout::oracle_reference(false);
            let loaded = pair(
                &mut engines,
                Message {
                    t: 1.0,
                    body: MessageBody::Load(Load { archive: bytes, hash: None, bindings: None }),
                },
            );
            let Reply::Load(loaded) = loaded else { panic!("actual Load reply") };
            assert!(loaded.ok && loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
            let mut environment = engines[0].environment().clone();
            environment.viewport.width = 300.0;
            environment.viewport.height = 200.0;
            pair(
                &mut engines,
                Message {
                    t: 2.0,
                    body: MessageBody::Launch(desen_frame::Launch {
                        seed: 7,
                        environment,
                        storage: Vec::new(),
                        deep_link: None,
                        cursors: Vec::new(),
                    }),
                },
            );
            for t in [3.0, 19.0, 35.0] {
                pair(&mut engines, Message { t, body: MessageBody::Tick });
            }
            let root = engines[0].pipeline().things().next().expect("actual authored root");
            let identity = engines[0].identity(root).expect("actual runtime identity");
            for engine in &mut engines {
                assert_eq!(engine.state(&identity, "offset"), Some(Value::Number(0.0)));
            }
            // Real authored source mutation drives the one-way scroll input.
            pair(&mut engines, key(40.0, 1, "F2", KeyPhase::Down));
            pair(&mut engines, key(41.0, 2, "F2", KeyPhase::Up));
            let message = Message { t: 51.0, body: MessageBody::Tick };
            let (a, work) = one_step(&mut engines[0], false, message.clone());
            let (b, reference_work) = one_step(&mut engines[1], true, message);
            assert_eq!(a, b, "Frame/semantics/request/diagnostic output drift");
            assert_eq!(engines[0].oracle_observation(), engines[1].oracle_observation());
            for engine in &mut engines {
                assert_eq!(engine.state(&identity, "offset"), Some(Value::Number(2.0)));
            }
            assert!(work.target.iter().sum::<usize>() > 0, "actual owner work must remain observable");
            println!(
                "frontier nested={nested} rows={rows}: actual={work:?} full={reference_work:?} total_observed={}",
                work.target.iter().sum::<usize>() + work.rows + work.paint.iter().sum::<usize>()
            );
            costs.push(work.target.iter().sum::<usize>());
            total_costs
                .push(work.target.iter().sum::<usize>() + work.rows + work.paint.iter().sum::<usize>());
            // Separate non-scroll source changes exercise actual semantics,
            // measurements, shifted siblings and overflow, without claiming
            // every changed logical frame is free to compute.
            for (i, name) in ["F3", "F4", "F4"].into_iter().enumerate() {
                let t = 70.0 + i as f64 * 40.0;
                pair(&mut engines, key(t, 3 + i as u64 * 2, name, KeyPhase::Down));
                pair(&mut engines, key(t + 1.0, 4 + i as u64 * 2, name, KeyPhase::Up));
                pair(&mut engines, Message { t: t + 10.0, body: MessageBody::Tick });
                pair(&mut engines, Message { t: t + 26.0, body: MessageBody::Tick });
            }
        }
        assert!(
            costs[1] <= costs[0] * 2 && costs[2] <= costs[0] * 2,
            "fixed visible geometry must not make these actual compute/readout visits scale with dormant rows: {costs:?}"
        );
        assert!(
            total_costs[1] <= total_costs[0] * 2 && total_costs[2] <= total_costs[0] * 2,
            "the complete camera compute/readout/paint work must not scale with dormant rows: {total_costs:?}"
        );
    }
}
fn clipping_archive(rows: usize, nested: bool) -> Vec<u8> {
    let mut entries =
        Archive::read(&archive(rows, nested)).expect("the existing authored fixture archive").into_entries();
    let source = entries
        .iter_mut()
        .find(|entry| entry.path == "screens/home.dsn")
        .expect("the actual authored source file");
    let original = std::str::from_utf8(&source.bytes).expect("authored UTF8");
    assert_eq!(original.matches("existence.enabled: $entry == 2 ? $enabled : true").count(), 1);
    let text = original
        .replace(
            "existence.enabled: $entry == 2 ? $enabled : true",
            "appearance.clipping: $entry == 2 ? $clipped : false",
        )
        .replace("$enabled = true", "$clipped = false")
        .replace("$enabled", "$clipped");
    source.bytes = text.into_bytes();
    Archive::from_entries(entries).expect("the same real fixture package").to_bytes()
}
#[test]
fn one_authored_clipping_row_change_keeps_full_reference_without_dormant_source_scans() {
    for nested in [false, true] {
        let mut costs = Vec::new();
        for rows in [32usize, 128, 512] {
            let mut engines = [Engine::new(), Engine::new()];
            engines[1].pipeline.layout = Layout::oracle_reference(false);
            let loaded = pair(
                &mut engines,
                Message {
                    t: 1.0,
                    body: MessageBody::Load(Load {
                        archive: clipping_archive(rows, nested),
                        hash: None,
                        bindings: None,
                    }),
                },
            );
            let Reply::Load(loaded) = loaded else { panic!("actual source frontier Load") };
            assert!(loaded.ok && loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
            let mut environment = engines[0].environment().clone();
            environment.viewport.width = 300.0;
            environment.viewport.height = 200.0;
            pair(
                &mut engines,
                Message {
                    t: 2.0,
                    body: MessageBody::Launch(desen_frame::Launch {
                        seed: 7,
                        environment,
                        storage: Vec::new(),
                        deep_link: None,
                        cursors: Vec::new(),
                    }),
                },
            );
            for t in [3.0, 19.0, 35.0] {
                pair(&mut engines, Message { t, body: MessageBody::Tick });
            }
            let root = engines[0].pipeline().things().next().expect("actual authored root");
            let identity = engines[0].identity(root).expect("actual runtime identity");
            let target = engines[0].find(&format!("{identity}/rows/row[2]")).expect("the actual changed row");
            assert!(engines[0].bounds(target).is_some());
            let ids: Vec<_> = engines[0].pipeline().things().collect();
            let settled: Vec<_> = ids.iter().map(|&id| engines[0].bounds(id)).collect();
            let before = engines[0].oracle_observation();
            for engine in &mut engines {
                assert_eq!(engine.state(&identity, "clipped"), Some(Value::Boolean(false)));
                assert_eq!(engine.state(&identity, "offset"), Some(Value::Number(0.0)));
                assert_eq!(engine.state(&identity, "large"), Some(Value::Boolean(false)));
            }
            // No F2/camera or F4/geometry mutation occurs in this trace.
            // Only row[2]'s authored clipping branch reads this changed source.
            pair(&mut engines, key(40.0, 1, "F3", KeyPhase::Down));
            pair(&mut engines, key(41.0, 2, "F3", KeyPhase::Up));
            let message = Message { t: 51.0, body: MessageBody::Tick };
            let (actual, work) = one_step(&mut engines[0], false, message.clone());
            let (full, reference_work) = one_step(&mut engines[1], true, message);
            assert_eq!(
                actual, full,
                "complete Frame/semantics/request/diagnostic drift after one real source change"
            );
            assert_eq!(engines[0].oracle_observation(), engines[1].oracle_observation());
            assert_ne!(engines[0].oracle_observation(), before, "the real authored source task must execute");
            for engine in &mut engines {
                assert_eq!(engine.state(&identity, "clipped"), Some(Value::Boolean(true)));
                assert_eq!(engine.state(&identity, "offset"), Some(Value::Number(0.0)));
                assert_eq!(engine.state(&identity, "large"), Some(Value::Boolean(false)));
                assert_eq!(engine.pipeline().things().collect::<Vec<_>>(), ids);
                assert_eq!(
                    ids.iter().map(|&id| engine.bounds(id)).collect::<Vec<_>>(),
                    settled,
                    "nongeometry source update preserves every actual native bound"
                );
            }
            let Reply::Tick(out) = &actual else { panic!("actual source frontier Tick") };
            assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);

            println!("source-frontier nested={nested} rows={rows}: actual={work:?} full={reference_work:?}");
            costs.push(work);
        }
        let observed: Vec<_> = costs
            .iter()
            .map(|w| w.target.iter().sum::<usize>() + w.rows + w.paint.iter().sum::<usize>())
            .collect();
        assert!(
            observed[1] <= observed[0] * 2 && observed[2] <= observed[0] * 2,
            "one actual clipping source update with fixed native geometry must not scan dormant rows: total={observed:?}; raw={costs:?}"
        );
    }
}

#[test]
fn one_authored_local_measurement_change_keeps_full_reference_without_dormant_source_scans() {
    for nested in [false, true] {
        let mut costs = Vec::new();
        for rows in [32usize, 128, 512] {
            let mut engines = [Engine::new(), Engine::new()];
            engines[1].pipeline.layout = Layout::oracle_reference(false);
            let loaded = pair(
                &mut engines,
                Message {
                    t: 1.0,
                    body: MessageBody::Load(Load {
                        archive: archive(rows, nested),
                        hash: None,
                        bindings: None,
                    }),
                },
            );
            let Reply::Load(loaded) = loaded else { panic!("actual local measurement Load") };
            assert!(loaded.ok && loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
            let mut environment = engines[0].environment().clone();
            environment.viewport.width = 300.0;
            environment.viewport.height = 200.0;
            pair(
                &mut engines,
                Message {
                    t: 2.0,
                    body: MessageBody::Launch(desen_frame::Launch {
                        seed: 7,
                        environment,
                        storage: Vec::new(),
                        deep_link: None,
                        cursors: Vec::new(),
                    }),
                },
            );
            for t in [3.0, 19.0, 35.0] {
                pair(&mut engines, Message { t, body: MessageBody::Tick });
            }
            let root = engines[0].pipeline().things().next().expect("actual authored root");
            let identity = engines[0].identity(root).expect("actual runtime identity");
            let target = engines[0].find(&format!("{identity}/rows/row[2]")).expect("the actual changed row");
            for engine in &mut engines {
                assert_eq!(engine.state(&identity, "large"), Some(Value::Boolean(false)));
                assert_eq!(engine.bounds(target).expect("settled authored row").height, 20.0);
            }
            // This is a real, locally measurable Style change, not a camera
            // or Facts-only update. Later rows move; the full reference must
            // retain every actual position while work stays with the window.
            pair(&mut engines, key(40.0, 1, "F4", KeyPhase::Down));
            pair(&mut engines, key(41.0, 2, "F4", KeyPhase::Up));
            let message = Message { t: 51.0, body: MessageBody::Tick };
            let (actual, work) = one_step(&mut engines[0], false, message.clone());
            let (full, reference_work) = one_step(&mut engines[1], true, message);
            assert_eq!(actual, full, "complete local measurement output drift");
            assert_eq!(engines[0].oracle_observation(), engines[1].oracle_observation());
            for engine in &mut engines {
                assert_eq!(engine.state(&identity, "large"), Some(Value::Boolean(true)));
                assert_eq!(engine.state(&identity, "offset"), Some(Value::Number(0.0)));
                assert_eq!(engine.bounds(target).expect("actually remeasured row").height, 25.0);
            }
            let ids: Vec<_> = engines[0].pipeline().things().collect();
            assert_eq!(ids, engines[1].pipeline().things().collect::<Vec<_>>());
            for id in ids {
                assert_eq!(engines[0].bounds(id), engines[1].bounds(id), "shifted geometry at {id}");
            }
            println!(
                "local-measure-frontier nested={nested} rows={rows}: actual={work:?} full={reference_work:?}"
            );
            costs.push(work);
        }
        let observed: Vec<_> = costs
            .iter()
            .map(|w| w.target.iter().sum::<usize>() + w.rows + w.paint.iter().sum::<usize>())
            .collect();
        assert!(
            observed[1] <= observed[0] * 2 && observed[2] <= observed[0] * 2,
            "one real local size change must not scan dormant rows: total={observed:?}; raw={costs:?}"
        );
    }
}

fn update_consumer_archive(rows: usize, listener: bool, two: bool) -> Vec<u8> {
    let mut entries = Archive::read(&archive(rows, false)).expect("actual source package").into_entries();
    let source = entries.iter_mut().find(|e| e.path == "screens/home.dsn").unwrap();
    let text = std::str::from_utf8(&source.bytes).unwrap();
    let own = if listener { "" } else { "        lifecycle.update: increment $updates\n" };
    let observer = if listener {
        "\n      thing observer\n        existence.mounted: $entry == 2\n        geometry.size: 0\n        events.listen.cell.lifecycle.update: increment $updates\n"
    } else {
        ""
    };
    let mut child = format!(
        "\n      thing cell\n        existence.mounted: $entry == 2\n        geometry.size.width: fill\n        geometry.size.height: fill\n{own}{observer}"
    );
    if two {
        // Two actual distant consumer owners; only row[2]'s height changes.
        child = child.replace("$entry == 2", &format!("$entry == 2 or $entry == {}", rows - 2));
    }
    assert_eq!(text.matches("$large = false").count(), 1);
    source.bytes =
        format!("{}{child}", text.replace("$large = false", "$large = false, $updates = 0")).into_bytes();
    Archive::from_entries(entries).expect("ordinary authored listener package").to_bytes()
}

fn local_update_consumer_work(listener: bool, two: bool) {
    let mut costs = Vec::new();
    for rows in [32usize, 128, 512] {
        let mut engines = [Engine::new(), Engine::new()];
        engines[1].pipeline.layout = Layout::oracle_reference(false);
        let Reply::Load(load) = pair(
            &mut engines,
            Message {
                t: 1.0,
                body: MessageBody::Load(Load {
                    archive: update_consumer_archive(rows, listener, two),
                    hash: None,
                    bindings: None,
                }),
            },
        ) else {
            panic!("real Load")
        };
        assert!(load.ok && load.diagnostics.is_empty(), "{:?}", load.diagnostics);
        let mut environment = engines[0].environment().clone();
        environment.viewport.width = 300.0;
        environment.viewport.height = 200.0;
        pair(
            &mut engines,
            Message {
                t: 2.0,
                body: MessageBody::Launch(desen_frame::Launch {
                    seed: 7,
                    environment,
                    storage: Vec::new(),
                    deep_link: None,
                    cursors: Vec::new(),
                }),
            },
        );
        for t in [3.0, 19.0, 35.0] {
            pair(&mut engines, Message { t, body: MessageBody::Tick });
        }
        let root = engines[0].pipeline().things().next().unwrap();
        let identity = engines[0].identity(root).unwrap();
        let target =
            engines[0].find(&format!("{identity}/rows/row[2]/cell")).expect("the actual consumer target");
        for engine in &mut engines {
            assert_eq!(
                engine.state(&identity, "updates"),
                Some(Value::Number(0.0)),
                "first layout is not an update"
            );
            assert_eq!(engine.bounds(target).unwrap().height, 20.0);
        }
        pair(&mut engines, key(40.0, 1, "F4", KeyPhase::Down));
        pair(&mut engines, key(41.0, 2, "F4", KeyPhase::Up));
        let _ = crate::runtime::Runtime::take_lifecycle_visits();
        let _ = crate::runtime::Runtime::take_lifecycle_order_scans();
        let message = Message { t: 51.0, body: MessageBody::Tick };
        let (actual, work) = one_step(&mut engines[0], false, message.clone());
        let lifecycle = crate::runtime::Runtime::take_lifecycle_visits();
        let order = crate::runtime::Runtime::take_lifecycle_order_scans();
        let (full, reference_work) = one_step(&mut engines[1], true, message);
        assert_eq!(actual, full, "full output with a real live update consumer");
        assert_eq!(engines[0].oracle_observation(), engines[1].oracle_observation());
        for engine in &mut engines {
            assert_eq!(
                engine.state(&identity, "updates"),
                Some(Value::Number(1.0)),
                "the actual own/listener body must run once"
            );
            assert_eq!(engine.bounds(target).unwrap().height, 25.0);
        }
        let ids: Vec<_> = engines[0].pipeline().things().collect();
        assert_eq!(ids, engines[1].pipeline().things().collect::<Vec<_>>());
        for id in ids {
            assert_eq!(engines[0].bounds(id), engines[1].bounds(id));
        }
        let observed = work.target.iter().sum::<usize>()
            + work.rows
            + work.paint.iter().sum::<usize>()
            + lifecycle
            + order;
        println!(
            "scoped-consumer listener={listener} two={two} rows={rows}: actual={work:?} lifecycle={lifecycle} order={order} full={reference_work:?}"
        );
        costs.push(observed);
    }
    assert!(
        costs[1] <= costs[0] * 2 && costs[2] <= costs[0] * 2,
        "one real own/listener consumer must not scan dormant copies: {costs:?}"
    );
}

#[test]
fn one_real_mounted_update_handler_keeps_local_frontier_proportional() {
    local_update_consumer_work(false, false);
    dormant_tail_callback_after_prefix_change(false);
}

#[test]
fn one_real_resolved_update_listener_keeps_local_frontier_proportional() {
    local_update_consumer_work(true, false);
    dormant_tail_callback_after_prefix_change(true);
    dormant_tail_listener_remounts_with_fresh_target_without_reusing_initial_baseline();
}

#[test]
fn two_sparse_resolved_update_listeners_reuse_real_native_order() {
    local_update_consumer_work(true, true);
}

// Supplemental safety coverage after each existing actual-RED work guard.
// These helper assertions are not independently claimed as regression RED.
fn dormant_tail_archive(rows: usize, listener: bool) -> Vec<u8> {
    let mut entries = Archive::read(&archive(rows, false)).expect("actual source package").into_entries();
    let source = entries.iter_mut().find(|e| e.path == "screens/home.dsn").unwrap();
    let text = std::str::from_utf8(&source.bytes).unwrap();
    let own = if listener {
        ""
    } else {
        "      lifecycle.update: [add self.identity.name to $events, add self.geometry.space.bounds(world).y to $positions]\n"
    };
    let observer = if listener {
        "\n      thing observer\n        geometry.size: 0\n        events.listen.tail.lifecycle.update: [add @tail.identity.name to $events, add @tail.geometry.space.bounds(world).y to $positions]\n"
    } else {
        ""
    };
    let commands = format!(
        "  interaction.keyboard.key(\"F4\"): set $large = not $large\n  interaction.keyboard.key(\"F5\"): set $offset = {}\n  interaction.keyboard.key(\"F6\"): set $offset = 0\n  interaction.keyboard.key(\"F7\"): [set $events = [], set $positions = []]\n  interaction.keyboard.key(\"F8\"): set $tail = not $tail",
        rows * 20 - 180,
    );
    assert_eq!(text.matches("$large = false").count(), 1);
    assert_eq!(text.matches("  interaction.keyboard.key(\"F4\"): set $large = not $large").count(), 1);
    let text = text
        .replace(
            "$large = false",
            "$large = false, $tail = true, $events: list<text> = [], $positions: list<number> = []",
        )
        .replace("  interaction.keyboard.key(\"F4\"): set $large = not $large", &commands);
    // A singleton authored each after the main repeat has native virtual
    // membership. A plain non-each sibling is not a virtual item (S7).
    // Its first measured baseline still comes from real camera movement.
    source.bytes = format!(
        "{text}\n    thing tail\n      structure.each: [0] as $tailEntry\n      existence.mounted: $tail\n      geometry.size.width: fill\n      geometry.size.height: 20\n      appearance.fill.color: #FF9900\n{own}{observer}"
    ).into_bytes();
    Archive::from_entries(entries).expect("ordinary authored tail package").to_bytes()
}

fn dormant_tail_key(engines: &mut [Engine; 2], name: &str, time: f64, id: u64) {
    pair(engines, key(time, id, name, KeyPhase::Down));
    pair(engines, key(time + 1.0, id + 1, name, KeyPhase::Up));
    pair(engines, Message { t: time + 11.0, body: MessageBody::Tick });
}

fn dormant_tail_launch(rows: usize, listener: bool) -> ([Engine; 2], Rc<str>, ThingId) {
    let mut engines = [Engine::new(), Engine::new()];
    engines[1].pipeline.layout = Layout::oracle_reference(false);
    let Reply::Load(load) = pair(
        &mut engines,
        Message {
            t: 1.0,
            body: MessageBody::Load(Load {
                archive: dormant_tail_archive(rows, listener),
                hash: None,
                bindings: None,
            }),
        },
    ) else {
        panic!("real Load")
    };
    assert!(load.ok && load.diagnostics.is_empty(), "{:?}", load.diagnostics);
    let mut environment = engines[0].environment().clone();
    environment.viewport.width = 300.0;
    environment.viewport.height = 200.0;
    pair(
        &mut engines,
        Message {
            t: 2.0,
            body: MessageBody::Launch(desen_frame::Launch {
                seed: 7,
                environment,
                storage: Vec::new(),
                deep_link: None,
                cursors: Vec::new(),
            }),
        },
    );
    for t in [3.0, 19.0, 35.0] {
        pair(&mut engines, Message { t, body: MessageBody::Tick });
    }
    let root = engines[0].pipeline().things().next().unwrap();
    let identity = engines[0].identity(root).unwrap();
    let tail = engines[0].find(&format!("{identity}/rows/tail[0]")).expect("actual tail mount");
    dormant_tail_warm_and_return(&mut engines, tail, 40.0, 1);
    (engines, identity, tail)
}

fn dormant_tail_warm_and_return(engines: &mut [Engine; 2], tail: ThingId, time: f64, id: u64) {
    dormant_tail_key(engines, "F5", time, id);
    for delta in [27.0, 43.0] {
        pair(engines, Message { t: time + delta, body: MessageBody::Tick });
    }
    for engine in engines.iter() {
        let node = engine.pipeline().node_of(tail).expect("listed tail");
        let layout = engine.pipeline().layout().node(node).expect("actual tail geometry");
        assert!(layout.seen && !layout.culled, "scrolling must establish the actual placed baseline");
        assert!(engine.pipeline().layout().laid_out_last(engine.pipeline().tree(), node));
        let bounds = engine.bounds(tail).unwrap();
        assert!(
            bounds.y < 200.0 && bounds.y + bounds.height > 0.0,
            "the tail was actually visible: {bounds:?}"
        );
    }
    dormant_tail_key(engines, "F6", time + 50.0, id + 2);
    for delta in [77.0, 93.0] {
        pair(engines, Message { t: time + delta, body: MessageBody::Tick });
    }
    dormant_tail_key(engines, "F7", time + 100.0, id + 4);
}

fn dormant_tail_assert_unretained(engine: &Engine, tail: ThingId) -> Rect {
    let node = engine.pipeline().node_of(tail).expect("listed tail");
    let layout = engine.pipeline().layout().node(node).expect("actual projected tail");
    assert!(layout.seen && layout.culled, "the placed baseline must now be genuinely culled");
    assert!(
        !engine.pipeline().layout().laid_out_last(engine.pipeline().tree(), node),
        "a listener cannot force layout retention"
    );
    assert!(
        !engine.pipeline.retained_layout.contains(&tail),
        "no focus/capture or other retained-layout hold"
    );
    layout.frame
}

fn dormant_tail_callback_after_prefix_change(listener: bool) {
    for rows in [32usize, 128, 512] {
        let (mut engines, identity, tail) = dormant_tail_launch(rows, listener);
        for engine in &mut engines {
            assert_eq!(engine.state(&identity, "events"), Some(Value::list(Vec::new())));
            assert_eq!(engine.state(&identity, "positions"), Some(Value::list(Vec::new())));
            assert_eq!(dormant_tail_assert_unretained(engine, tail).y, (rows * 20) as f64);
        }
        // Only row[2]'s real height changes. The dormant tail's parent-local
        // border-box moves by 5 even though its backing row stays culled.
        dormant_tail_key(&mut engines, "F4", 160.0, 7);
        for engine in &mut engines {
            assert_eq!(engine.state(&identity, "large"), Some(Value::Boolean(true)));
            assert_eq!(engine.state(&identity, "offset"), Some(Value::Number(0.0)));
            assert_eq!(
                engine.state(&identity, "events"),
                Some(Value::list(vec![Value::text("tail")])),
                "independent expected callback identity/count; shared Runtime oracle agreement alone is insufficient"
            );
            assert_eq!(
                engine.state(&identity, "positions"),
                Some(Value::list(vec![Value::Number((rows * 20 + 5) as f64)])),
                "the callback must see the exact newly projected position"
            );
            assert_eq!(dormant_tail_assert_unretained(engine, tail).y, (rows * 20 + 5) as f64);
        }
        pair(&mut engines, Message { t: 187.0, body: MessageBody::Tick });
        for engine in &mut engines {
            assert_eq!(
                engine.state(&identity, "events"),
                Some(Value::list(vec![Value::text("tail")])),
                "quiet tick cannot repeat the callback"
            );
        }
    }
}

fn dormant_tail_listener_remounts_with_fresh_target_without_reusing_initial_baseline() {
    let rows = 32;
    let (mut engines, identity, old_tail) = dormant_tail_launch(rows, true);
    dormant_tail_key(&mut engines, "F8", 160.0, 7);
    for engine in &mut engines {
        assert!(engine.find(&format!("{identity}/rows/tail[0]")).is_none());
        assert_eq!(engine.bounds(old_tail), None, "the released target is detached");
        assert_eq!(engine.state(&identity, "events"), Some(Value::list(Vec::new())));
    }
    dormant_tail_key(&mut engines, "F8", 180.0, 9);
    let new_tail = engines[0].find(&format!("{identity}/rows/tail[0]")).expect("actual new target");
    assert_ne!(new_tail, old_tail, "the released mount serial is never reused");
    for engine in &mut engines {
        assert_eq!(engine.find(&format!("{identity}/rows/tail[0]")), Some(new_tail));
        assert_eq!(
            engine.state(&identity, "events"),
            Some(Value::list(Vec::new())),
            "remount is an initial layout, not update"
        );
    }
    dormant_tail_warm_and_return(&mut engines, new_tail, 200.0, 11);
    dormant_tail_key(&mut engines, "F4", 320.0, 17);
    for engine in &mut engines {
        assert_eq!(
            engine.state(&identity, "events"),
            Some(Value::list(vec![Value::text("tail")])),
            "the remounted listener must resolve the current target generation"
        );
        assert_eq!(engine.state(&identity, "positions"), Some(Value::list(vec![Value::Number(645.0)])));
        assert_eq!(dormant_tail_assert_unretained(engine, new_tail).y, 645.0);
    }
}
