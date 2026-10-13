//! Listing preserves mount identities while keyed copies move or remount.

use super::*;
use crate::runtime::{Event as RuntimeEvent, LaunchOptions, NoHost, Payload as RuntimePayload, TaskKind};
use crate::value::ThingRef;

fn list(running: &mut running::Running, out: &mut Vec<SceneThing>) {
    running.things(out);
    let infos = running.runtime().things();
    assert_eq!(out.len(), infos.len());
    for (thing, info) in out.iter().zip(infos) {
        assert_eq!(thing.id, info.mount_seq);
        assert_eq!(running.ref_of(thing.id), Some(info.thing));
        assert_eq!(running.id_of(info.thing), Some(thing.id));
        assert_eq!(thing.parent, info.parent.and_then(|p| running.id_of(p)));
    }
}

fn fire(running: &mut running::Running, root: ThingRef, path: &str) {
    let event = RuntimeEvent::ontology(path).unwrap();
    running.runtime_mut().dispatch_event(
        &mut NoHost,
        TaskKind::Input { activation: true },
        2.0,
        root,
        &event,
        &RuntimePayload::none(),
    );
    assert!(running.runtime_mut().take_diagnostics().is_empty());
}

#[test]
fn unchanged_listings_keep_identity_maps_through_reorder_and_remount() {
    let app = "thing app\n  state.local: { $items: list<text> = [\"a\", \"b\", \"c\"] }\n  \
        interaction.pointer.click: set $items = reverse($items)\n  \
        interaction.pointer.context: set $items = filter($items, $i -> $i != \"a\")\n  \
        interaction.pointer.double-click: set $items = [\"a\", \"b\", \"c\"]\n\n  \
        thing row\n    structure.each: $items\n\n  \
        thing other\n    structure.each: [\"x\", \"y\"]\n";
    let package =
        crate::compile::tests::package_of(&[("package.dsn", package::MANIFEST), ("screens/app.dsn", app)]);
    let mut running = running::Running::new(&package).unwrap();
    running.runtime_mut().launch(&mut NoHost, LaunchOptions::headless(7, 1.0));
    assert!(running.runtime_mut().take_diagnostics().is_empty());
    let mut out = Vec::new();
    list(&mut running, &mut out);
    assert_eq!(running.name_builds, 1);
    let root = running.ref_of(out[0].id).unwrap();
    let initial = out.clone();
    let a = running.ref_of(initial[1].id).unwrap();
    let rows = initial[1].each.unwrap();
    let others = initial[4].each.unwrap();
    assert_ne!(rows, others);
    assert!(initial[1..4].iter().all(|t| t.each == Some(rows)));
    assert!(initial[4..].iter().all(|t| t.each == Some(others)));
    for _ in 0..3 {
        list(&mut running, &mut out);
        assert_eq!(out, initial);
        assert_eq!(running.name_builds, 1, "unchanged identity maps were rebuilt");
        assert_eq!(running.listing_builds, 1);
    }

    fire(&mut running, root, "interaction.pointer.click");
    list(&mut running, &mut out);
    assert_eq!(out[1..4], [initial[3], initial[2], initial[1]]);
    assert_eq!(out[4..], initial[4..]);
    assert_eq!(running.name_builds, 1, "moving copies changed no identity mapping");
    assert_eq!(running.listing_builds, 2);

    fire(&mut running, root, "interaction.pointer.context");
    list(&mut running, &mut out);
    assert_eq!(out[1..3], [initial[3], initial[2]]);
    assert_eq!(running.name_builds, 2);
    assert_eq!(running.listing_builds, 3);
    assert_eq!(running.id_of(a), None);
    assert_eq!(running.ref_of(initial[1].id), None);

    fire(&mut running, root, "interaction.pointer.double-click");
    list(&mut running, &mut out);
    assert_eq!(running.name_builds, 3);
    assert_eq!(running.listing_builds, 4);
    assert_ne!(out[1].id, initial[1].id, "a new mounting has a new serial");
    assert_ne!(running.ref_of(out[1].id), Some(a));
    assert_eq!(out[1].each, Some(rows));
    assert_eq!(out[2..], initial[2..]);
    assert_eq!(running.id_of(a), None);
    assert_eq!(running.ref_of(initial[1].id), None);
    let remounted = out.clone();
    list(&mut running, &mut out);
    assert_eq!(out, remounted);
    assert_eq!(running.name_builds, 3);
    assert_eq!(running.listing_builds, 4);
}

#[test]
fn stable_structure_reuses_listing_after_unrelated_writes() {
    let app = "thing app\n  state.local: { $count: number = 0 }\n  \
        interaction.pointer.click: set $count = $count + 1\n\n  \
        thing row\n    structure.each: [\"a\", \"b\", \"c\"]\n";
    let package =
        crate::compile::tests::package_of(&[("package.dsn", package::MANIFEST), ("screens/app.dsn", app)]);
    let mut running = running::Running::new(&package).unwrap();
    running.runtime_mut().launch(&mut NoHost, LaunchOptions::headless(7, 1.0));
    let mut out = Vec::new();
    list(&mut running, &mut out);
    let initial = out.clone();
    let root = running.ref_of(out[0].id).unwrap();
    for count in 1..=4 {
        fire(&mut running, root, "interaction.pointer.click");
        assert_eq!(
            running.runtime_mut().state(&mut NoHost, root, "count"),
            Some(Value::Number(f64::from(count))),
        );
        list(&mut running, &mut out);
        assert_eq!(out, initial);
        assert_eq!(running.listing_builds, 1, "state-only writes rebuilt the mounted tree listing");
    }
}

#[test]
fn fixed_scene_reads_keep_the_reactive_graph_unchanged() {
    let package = crate::compile::tests::package_of(&[
        ("package.dsn", package::MANIFEST),
        ("screens/app.dsn", "thing app\n"),
    ]);
    let mut running = running::Running::new(&package).unwrap();
    running.runtime_mut().launch(&mut NoHost, LaunchOptions::headless(7, 1.0));
    let mut things = Vec::new();
    list(&mut running, &mut things);
    let pipeline = Pipeline::new();
    let geometry = pipeline.geometry();
    let mark = running.runtime().mark();
    for _ in 0..4 {
        assert_eq!(
            running.leaf(&geometry, things[0].id, Leaf::of("existence.opacity").unwrap()),
            Value::Number(1.0),
        );
        assert_eq!(running.runtime().mark(), mark, "fixed scene input allocates no reactive cell");
        assert!(running.unchanged_leaves_since(things[0].id, &[], mark));
    }
    assert_eq!(running.leaf(&geometry, u64::MAX, Leaf::of("existence.opacity").unwrap()), Value::Number(1.0),);
}

#[test]
fn consecutive_reference_queries_follow_reorder_and_remount() {
    let source = r#"thing app
  state.local: { $items: list<text> = ["a", "b", "c"], $width = 40 }
  interaction.pointer.click: [set $items = reverse($items), increment $width]
  interaction.pointer.context: set $items = filter($items, $item -> $item != "a")
  interaction.pointer.double-click: set $items = ["a", "b", "c"]

  thing row
    geometry.size.width: $width
    structure.each: $items
"#;
    let package =
        crate::compile::tests::package_of(&[("package.dsn", package::MANIFEST), ("screens/app.dsn", source)]);
    let mut running = running::Running::new(&package).unwrap();
    running.runtime_mut().launch(&mut NoHost, LaunchOptions::headless(7, 1.0));
    let mut out = Vec::new();
    list(&mut running, &mut out);
    let initial = out.clone();
    let root = running.ref_of(initial[0].id).unwrap();
    let a = running.ref_of(initial[1].id).unwrap();
    let pipeline = Pipeline::new();
    let geometry = pipeline.geometry();
    let width = Leaf::of("geometry.size.width").unwrap();
    let mut costs = Vec::new();
    for (step, event) in [
        None,
        Some("interaction.pointer.click"),
        Some("interaction.pointer.context"),
        Some("interaction.pointer.double-click"),
    ]
    .into_iter()
    .enumerate()
    {
        // Leave the lookup on the removed serial, or the next serial while
        // it is still missing: rebuilding must invalidate either result.
        let primed = if step == 3 { initial[3].id + 1 } else { initial[1].id };
        let before = running.ref_of(primed);
        if let Some(event) = event {
            fire(&mut running, root, event);
            assert_eq!(running.ref_of(primed), before, "the listing remains the last snapshot");
        }
        running.things(&mut out);
        let expected = running
            .runtime()
            .things()
            .into_iter()
            .find(|info| info.mount_seq == primed)
            .map(|info| info.thing);
        assert_eq!(running.ref_of(primed), expected, "relisting invalidates cached hits and misses");
        list(&mut running, &mut out);
        let infos = running.runtime().things();
        assert_eq!(out.len(), infos.len());
        for info in &infos {
            // Alternating queries, misses and repeated hits all retain the
            // exact mapping, including the reference's mount generation.
            for _ in 0..3 {
                assert_eq!(running.ref_of(info.mount_seq), Some(info.thing));
                assert_eq!(running.ref_of(u64::MAX), None);
                assert_eq!(running.ref_of(info.mount_seq), Some(info.thing));
            }
            assert_eq!(running.id_of(info.thing), Some(info.mount_seq));
            if info.parent.is_some() {
                let expected = running.runtime_mut().leaf(&mut NoHost, info.thing, width);
                assert_eq!(running.leaf(&geometry, info.mount_seq, width), expected);
                assert_eq!(expected, Value::Number(if step == 0 { 40.0 } else { 41.0 }));
            }
        }
        match step {
            0 => assert_eq!(out, initial),
            1 => assert_eq!(out[1..], [initial[3], initial[2], initial[1]]),
            2 => {
                assert_eq!(out[1..], [initial[3], initial[2]]);
                assert_eq!(running.ref_of(initial[1].id), None);
                assert_eq!(running.id_of(a), None);
            }
            3 => {
                assert_ne!(out[1].id, initial[1].id);
                assert_ne!(running.ref_of(out[1].id), Some(a));
                assert_eq!(out[2..], initial[2..]);
                assert_eq!(running.ref_of(initial[1].id), None);
                assert_eq!(running.id_of(a), None);
            }
            _ => unreachable!(),
        }
        assert_eq!(
            running.runtime_mut().state(&mut NoHost, root, "items"),
            Some(
                crate::syntax::parse_expr(match step {
                    0 | 3 => "[\"a\", \"b\", \"c\"]",
                    1 => "[\"c\", \"b\", \"a\"]",
                    _ => "[\"c\", \"b\"]",
                })
                .unwrap()
            ),
        );
        assert!(running.runtime_mut().take_diagnostics().is_empty());

        // Measure real map lookups only after the complete value/identity
        // oracles: a sequence of reads of one listed thing needs one search.
        assert_eq!(running.ref_of(u64::MAX), None);
        running.take_ref_lookups();
        for _ in 0..32 {
            assert_eq!(running.ref_of(out[1].id), Some(infos[1].thing));
        }
        costs.push(running.take_ref_lookups());
    }
    assert_eq!(costs, vec![1; 4], "consecutive reads repeat the identity map search");
}

#[test]
fn a_listing_copies_no_names() {
    let app = "thing app\n  thing row\n    structure.each: [\"a\", \"b\", \"c\"]\n\n  thing other\n";
    let package =
        crate::compile::tests::package_of(&[("package.dsn", package::MANIFEST), ("screens/app.dsn", app)]);
    let mut running = running::Running::new(&package).unwrap();
    running.runtime_mut().launch(&mut NoHost, LaunchOptions::headless(7, 1.0));
    assert!(running.runtime_mut().take_diagnostics().is_empty());
    crate::runtime::Runtime::take_info_builds();
    let mut out = Vec::new();
    running.things(&mut out);
    assert_eq!(out.len(), 5);
    assert_eq!(crate::runtime::Runtime::take_info_builds(), 0, "listing copied each thing's names");
    let rows = out[1].each;
    assert!(rows.is_some() && out[1..4].iter().all(|t| t.each == rows));
    assert_eq!(out[4].each, None);
    list(&mut running, &mut out);
}
