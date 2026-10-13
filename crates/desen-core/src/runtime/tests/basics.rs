use super::*;
use crate::leaf;

/// 07 §6.6: the counter example, exactly.
#[test]
fn the_counter_watchers_behave_as_the_spec_says() {
    let package = package(
        "counter",
        &[(
            "screens/counter.dsn",
            "thing counter\n  content.text.value: \"Count {$count}\"\n  interaction.pointer.click: increment $count\n  \
             state.local: { $count = 0, $peak = 0 }\n  \
             logic.when($count, changes): if event.value > $peak then set $peak = event.value\n  \
             logic.when($count > 9): set $count = 0\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let counter = h.find("screens/counter.dsn#counter");
    for n in 1..=9 {
        let (_, result) = h.click(counter);
        assert_eq!(h.state(counter, "count"), Value::Number(f64::from(n)));
        assert_eq!(result.follow_ups, 1, "only the changes watcher runs");
    }
    assert_eq!(h.state(counter, "peak"), Value::Number(9.0));
    let (outcome, result) = h.click(counter);
    assert!(outcome.consumed);
    assert_eq!(h.state(counter, "count"), Value::Number(0.0));
    assert_eq!(h.state(counter, "peak"), Value::Number(10.0));
    assert_eq!(result.follow_ups, 3, "the task used three follow-up transactions");
    assert_eq!(h.leaf(counter, "content.text.value"), Value::text("Count 0"));
    assert!(h.diagnostics().is_empty());
}

/// 03 §5: the template layer's key runs first, then the instance's; the
/// emitted event is dispatched after both.
#[test]
fn template_layer_runs_before_the_instance_layer() {
    let package = package(
        "editor",
        &[
            (
                "templates/button.dsn",
                "thing button\n  interaction.pointer.click: [\n    add \"template\" to $log,\n    emit press,\n  ]\n  \
                 events.custom: [press]\n  structure.template: true\n  \
                 structure.parameters: { $label: text, $log: bind list<text> }\n  structure.example: { label: \"Save\" }\n",
            ),
            (
                "screens/editor.dsn",
                "thing editor\n  state.local: { $dirty = true, $log: list<text> = [] }\n\n  thing save\n    \
                 label: \"Save\"\n    log: $log\n    interaction.pointer.click: [\n      set $dirty = false,\n      \
                 add \"instance\" to $log,\n    ]\n    events.on.press: add \"press\" to $log\n    \
                 structure.instance: button\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let editor = h.find("screens/editor.dsn#editor");
    let save = h.find("screens/editor.dsn#editor/save");
    h.click(save);
    assert_eq!(h.state(editor, "log"), texts(&["template", "instance", "press"]));
    assert_eq!(h.state(editor, "dirty"), Value::Boolean(false));
    assert!(h.diagnostics().is_empty());
}

/// 07 §9: keyed copies move with their state when the source reorders; a
/// removed key unmounts only its copy.
#[test]
fn keyed_each_keeps_state_across_reorders() {
    let package = package(
        "list",
        &[(
            "screens/list.dsn",
            "thing list\n  interaction.pointer.double-click: set $items = reverse($items)\n  \
             interaction.pointer.context: set $items = filter($items, $i -> $i != \"a\")\n  \
             state.local: { $items: list<text> = [\"a\", \"b\", \"c\"] }\n\n  thing row\n    \
             content.text.value: $item\n    interaction.pointer.click: increment $n\n    \
             state.local: { $n = 0 }\n    structure.each: $items\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let list = h.find("screens/list.dsn#list");
    let b = h.find("screens/list.dsn#list/row[\"b\"]");
    h.click(b);
    h.click(b);
    assert_eq!(h.state(b, "n"), Value::Number(2.0));
    h.fire(list, "interaction.pointer.double-click", Payload::none());
    let order: Vec<String> =
        h.rt.children(list).iter().map(|r| h.rt.info(*r).unwrap().identity.to_string()).collect();
    assert_eq!(
        order,
        [
            "screens/list.dsn#list/row[\"c\"]",
            "screens/list.dsn#list/row[\"b\"]",
            "screens/list.dsn#list/row[\"a\"]"
        ]
    );
    assert!(h.rt.is_mounted(b), "the copy moved instead of remounting");
    assert_eq!(h.state(b, "n"), Value::Number(2.0));
    assert_eq!(h.state(b, "index"), Value::Number(1.0), "the index cell follows the new order");
    assert_eq!(h.leaf(b, "content.text.value"), Value::text("b"));
    let a = h.find("screens/list.dsn#list/row[\"a\"]");
    h.fire(list, "interaction.pointer.context", Payload::none());
    assert!(!h.rt.is_mounted(a));
    assert!(h.rt.is_mounted(b));
    assert_eq!(h.rt.children(list).len(), 2);
    assert!(h.diagnostics().is_empty());
}

/// 03 §11: own lines beat own spread, which beats template lines, which
/// beat the template's spread; `none` falls through; a failing line gives
/// the schema default without falling through.
#[test]
fn leaves_resolve_by_precedence() {
    let package = package(
        "s",
        &[
            (
                "templates/chip.dsn",
                "thing chip\n  layout.distribution.padding: 8\n  layout.distribution.padding.top: 4\n  \
                 appearance.border.radius: 6\n  content.text.value: \"template\"\n  structure.template: true\n  \
                 structure.spread: { appearance.fill.color: #FF0000, content.text.size: 20 }\n",
            ),
            (
                "screens/s.dsn",
                "thing s\n  state.local: { $compact = false, $zero = 0 }\n\n  thing tag\n    \
                 layout.distribution.padding: 12\n    appearance.border.radius: $compact ? 12 : none\n    \
                 content.text.size: 30 / $zero\n    structure.instance: chip\n    \
                 structure.spread: { content.text.value: \"spread\", geometry.size.width: 5 }\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let tag = h.find("screens/s.dsn#s/tag");
    assert_eq!(h.leaf(tag, "layout.distribution.padding.top"), Value::Number(12.0), "rank beats coverage");
    assert_eq!(h.leaf(tag, "appearance.border.radius.top-start"), Value::Number(6.0), "`none` falls through");
    assert_eq!(h.leaf(tag, "content.text.value"), Value::text("spread"), "own spread beats template lines");
    assert_eq!(h.leaf(tag, "geometry.size.width"), Value::Number(5.0));
    assert_eq!(
        h.leaf(tag, "appearance.fill.color"),
        Value::Color(crate::value::Color { r: 255, g: 0, b: 0, a: 255 }),
        "the template's spread is the weakest source"
    );
    // A failing candidate takes the default and does not fall through to
    // the template spread's 20.
    let default_size = h.leaf(tag, "content.text.size");
    assert_ne!(default_size, Value::Number(20.0));
    let diagnostics = h.diagnostics();
    assert!(diagnostics.iter().any(|d| d.starts_with("R7004")), "{diagnostics:?}");
}

/// 04 §3: a changed persisted state is written at the task's commit, and a
/// relaunch from the storage snapshot restores it.
#[test]
fn persisted_state_survives_a_relaunch() {
    let package = package(
        "notes",
        &[(
            "screens/notes.dsn",
            "thing notes\n  interaction.pointer.click: add \"x\" to $items\n  \
             state.local: { $items: list<text> = [] }\n  state.persistence: { $items key \"items\" }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let notes = h.find("screens/notes.dsn#notes");
    let (_, result) = h.click(notes);
    let address = persist::address("test", "app", "items", &[]);
    assert_eq!(
        result.effects,
        vec![Effect::StorageWrite { address, blob: b"{\"desen\":1,\"v\":[\"x\"]}".to_vec() }]
    );
    let (_, again) = h.click(notes);
    assert_eq!(again.effects.len(), 1);
    let snapshot = h.rt.storage_snapshot();
    let mut relaunched = Harness::launch_with(&package, snapshot);
    let notes = relaunched.find("screens/notes.dsn#notes");
    assert_eq!(relaunched.state(notes, "items"), texts(&["x", "x"]));
    assert!(relaunched.diagnostics().is_empty());

    // A blob that no longer fits the type gives the default and R7009.
    let bad = vec![(address, b"{\"desen\":1,\"v\":[1]}".to_vec())];
    let mut stale = Harness::launch_with(&package, bad);
    let notes = stale.find("screens/notes.dsn#notes");
    assert_eq!(stale.state(notes, "items"), texts(&[]));
    assert!(stale.diagnostics().iter().any(|d| d.starts_with("R7009")));
}

/// 04 §3.4, 07 §8.4 item 4: a write committed before its thing unmounts
/// later in the same task is still stored; the thing's own
/// `lifecycle.destroy` write during the unmounting is discarded.
#[test]
fn a_persisted_write_is_stored_when_its_thing_unmounts_in_the_task() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: set $show = false\n  state.local: { $show = true }\n\n  \
             thing c\n    existence.mounted: $show\n    interaction.pointer.click: set $v = 5\n    \
             lifecycle.destroy: set $v = 9\n    state.local: { $v = 0 }\n    \
             state.persistence: { $v key \"v\" }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let c = h.find("screens/s.dsn#s/c");
    let (_, result) = h.click(c);
    assert!(h.rt.find("screens/s.dsn#s/c").is_none(), "c unmounted in the task");
    let address = persist::address("test", "app", "v", &[]);
    assert_eq!(
        result.effects,
        vec![Effect::StorageWrite { address, blob: b"{\"desen\":1,\"v\":5}".to_vec() }]
    );
    assert!(h.diagnostics().is_empty());
    let mut relaunched = Harness::launch_with(&package, h.rt.storage_snapshot());
    let c = relaunched.find("screens/s.dsn#s/c");
    assert_eq!(relaunched.state(c, "v"), Value::Number(5.0));
}

/// 07 §15, 07 §4.3: a failing handler value rolls back its own writes and
/// emits; the next value still runs.
#[test]
fn a_failing_value_rolls_back_its_savepoint() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: [\n    set $a = 1,\n    set $list[5] = \"x\",\n  ]\n  \
             lifecycle.mount: set $b = 2\n  state.local: { $a = 0, $b = 0, $list: list<text> = [] }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.state(s, "b"), Value::Number(2.0), "lifecycle.mount ran at launch");
    let (outcome, _) = h.click(s);
    assert_eq!(h.state(s, "a"), Value::Number(0.0));
    assert!(outcome.consumed, "actions ran before the failure");
    let diagnostics = h.diagnostics();
    assert!(diagnostics.iter().any(|d| d.starts_with("R7002 screens/s.dsn#s")), "{diagnostics:?}");
}

/// 07 §8.2: `existence.mounted` mounts and unmounts; state starts fresh on
/// every mount.
#[test]
fn mounted_toggles_structure_and_resets_state() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.double-click: set $open = not $open\n  state.local: { $open = true }\n\n  \
             thing panel\n    existence.mounted: $open\n    interaction.pointer.click: increment $n\n    \
             state.local: { $n = 0 }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let panel = h.find("screens/s.dsn#s/panel");
    h.click(panel);
    assert_eq!(h.state(panel, "n"), Value::Number(1.0));
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert!(!h.rt.is_mounted(panel));
    assert!(h.rt.find("screens/s.dsn#s/panel").is_none());
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    let again = h.find("screens/s.dsn#s/panel");

    assert_ne!(again, panel, "a new mount is a new thing");
    assert_eq!(h.state(again, "n"), Value::Number(0.0));
}

/// Copies without mounted lines need no input; explicit lines in
/// either layer keep their normal reactive input and lifecycle behavior.
#[test]
fn default_mounted_inputs_do_not_schedule_computations() {
    let document = package(
        "s",
        &[
            ("templates/plain.dsn", "thing plain\n  structure.template: true\n"),
            (
                "templates/gated.dsn",
                "thing gated\n  existence.mounted: $show\n  structure.parameters: { $show: boolean }\n  \
                 structure.template: true\n",
            ),
            (
                "screens/s.dsn",
                "thing s\n  interaction.pointer.double-click: set $open = not $open\n  \
                 state.local: { $open = true, $created = 0, $mounted = 0, $destroyed = 0, $watched = 0 }\n\n  \
                 thing panel\n    existence.mounted: $open\n\n    thing child\n      \
                 interaction.pointer.click: increment $n\n      lifecycle.create: increment $created\n      \
                 lifecycle.mount: increment $mounted\n      lifecycle.destroy: increment $destroyed\n      \
                 logic.when(true): increment $watched\n      state.local: { $n = 0 }\n\n    \
                 thing literal\n      existence.mounted: true\n\n    thing absent\n      existence.mounted: false\n\n    \
                 thing instance\n      structure.instance: plain\n\n  thing gated\n    show: $open\n    \
                 structure.instance: gated\n",
            ),
        ],
    );
    let mut h = Harness::launch(&document);
    let s = h.find("screens/s.dsn#s");
    let child = h.find("screens/s.dsn#s/panel/child");
    let instance = h.find("screens/s.dsn#s/panel/instance");
    let input = |h: &Harness, thing| {
        let copy = h.rt.w.thing(thing).unwrap().copy;
        h.rt.w.copy(copy).unwrap().mounted
    };
    let fixed = [input(&h, child), input(&h, instance)];
    let copies = [h.rt.w.thing(child).unwrap().copy, h.rt.w.thing(instance).unwrap().copy];
    assert!(fixed.into_iter().all(|node| node.is_none()), "an absent mounted line needs no graph node");
    for identity in ["screens/s.dsn#s/panel", "screens/s.dsn#s/panel/literal", "screens/s.dsn#s/gated"] {
        assert!(matches!(
            h.rt.w.nodes.get(&input(&h, h.find(identity)).unwrap()),
            Some(world::NodeKind::Mounted { .. })
        ));
    }
    assert!(h.rt.find("screens/s.dsn#s/panel/absent").is_none());
    for name in ["created", "mounted", "watched"] {
        assert_eq!(h.state(s, name), Value::Number(1.0));
    }
    h.click(child);
    assert_eq!(h.state(child, "n"), Value::Number(1.0));
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert!(!h.rt.is_mounted(child));
    assert!(copies.into_iter().all(|copy| h.rt.w.copy(copy).is_none()), "removed copies leave their slots");
    assert!(h.rt.find("screens/s.dsn#s/gated").is_none());
    assert_eq!(h.state(s, "destroyed"), Value::Number(1.0));
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    let again = h.find("screens/s.dsn#s/panel/child");
    assert_ne!(again, child);
    assert_eq!(h.state(again, "n"), Value::Number(0.0));
    for name in ["created", "mounted", "watched"] {
        assert_eq!(h.state(s, name), Value::Number(2.0));
    }
    assert_eq!(input(&h, again), None);
    assert!(h.rt.find("screens/s.dsn#s/gated").is_some());
    assert!(h.diagnostics().is_empty());
}

/// A rolled back maintenance restores the copy, state and watcher without
/// a fixed input node, and still drops the old leaf presence node.
#[test]
fn default_mounted_inputs_are_recreated_after_a_maintenance_rollback() {
    let grow = vec!["set $text = \"{$text}{$text}\""; 20].join(",\n    ");
    let many = format!("[{}]", vec!["$text"; 100].join(", "));
    let document = package(
        "s",
        &[(
            "screens/s.dsn",
            &format!(
                "thing s\n  interaction.pointer.click: [{grow}]\n  \
                 interaction.pointer.double-click: set $big = true\n  \
                 interaction.pointer.context: set $big = false\n  \
                 state.local: {{ $big = false, $text = \"x\" }}\n\n  \
                 thing small\n    existence.mounted: not $big\n\n    thing child\n      \
                 interaction.pointer.click: [increment $count, stop]\n      \
                 logic.when($count, changes): increment $seen\n      state.local: {{ $count = 0, $seen = 0 }}\n\n  \
                 thing large\n    existence.mounted: $big\n    state.local: {{ $values: list<text> = {many} }}\n"
            ),
        )],
    );
    let mut h = Harness::launch(&document);
    let s = h.find("screens/s.dsn#s");
    let child = h.find("screens/s.dsn#s/small/child");
    let copy = h.rt.w.thing(child).unwrap().copy;
    h.leaf(child, "content.text.value");
    let before = h.rt.w.thing(child).unwrap().leaves.presence().unwrap();
    let reads = h.rt.resolve_read_leaves(child, &[crate::leaf!("content.text.value")]).unwrap();
    let empty = h.rt.resolve_read_leaves(child, &[]).unwrap();
    assert!(h.rt.resolved_reads_unchanged_since(&reads, child, h.rt.mark()));
    assert!(h.rt.resolved_reads_unchanged_since(&empty, child, h.rt.mark()));
    h.click(child);
    h.click(s);
    assert_eq!(h.state(child, "count"), Value::Number(1.0));
    assert_eq!(h.state(child, "seen"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    let diagnostics = h.diagnostics();
    assert!(diagnostics.iter().any(|d| d.starts_with("R7206")), "{diagnostics:?}");
    assert!(h.rt.is_mounted(child));
    let restored = h.rt.w.copy(copy).unwrap().mounted;
    assert!(!h.rt.g.contains(before));
    assert!(!h.rt.resolved_reads_unchanged_since(&reads, child, h.rt.mark()));
    assert!(!h.rt.resolved_reads_unchanged_since(&empty, child, h.rt.mark()));
    assert_eq!(restored, None, "the restored copy needs no mounted node");
    assert_eq!(h.state(child, "count"), Value::Number(1.0));
    h.fire(s, "interaction.pointer.context", Payload::none());
    assert!(h.diagnostics().is_empty());
    h.click(child);
    assert_eq!(h.state(child, "count"), Value::Number(2.0));
    assert_eq!(h.state(child, "seen"), Value::Number(2.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn unwritten_mounted_inputs_use_no_graph_slots() {
    fn document(explicit: bool) -> Package {
        let mounted = if explicit { "  existence.mounted: true\n" } else { "" };
        let badge = if explicit { "    existence.mounted: true\n" } else { "" };
        let template = format!(
            "thing unit\n{mounted}  structure.template: true\n  \
             structure.parameters: {{ $value: number, $log: bind list<text> }}\n  \
             state.local: {{ $count = 0, $seen = 0, $token: text = uid() }}\n  \
             logic.when($count, changes): increment $seen\n  \
             lifecycle.create: add \"create {{$value}}\" to $log\n  \
             lifecycle.mount: add \"mount {{$value}}\" to $log\n  \
             lifecycle.destroy: add \"destroy {{$value}}\" to $log\n  \
             interaction.pointer.click: [increment $count, stop]\n  \
             content.text.value: \"{{$count}}\"\n  input.value: $token\n  input.type: line\n  \
             accessibility.label: \"Unit\"\n\n  \
             thing badge\n{badge}    geometry.size.width: 100\n"
        );
        let grow = vec!["set $text = \"{$text}{$text}\""; 20].join(",\n    ");
        let many = format!("[{}]", vec!["$text"; 100].join(", "));
        let screen = format!(
            "thing s\n  state.local: {{ $items: list<number> = range(0, 8), $log: list<text> = [], \
             $big = false, $broken = false, $divisor = 0, $text = \"x\" }}\n  \
             interaction.pointer.click: [{grow}]\n  \
             interaction.pointer.double-click: set $items = reverse($items)\n  \
             interaction.pointer.context: set $items = slice($items, 0, count($items) - 1)\n  \
             interaction.pointer.wheel: set $items = range(0, 8)\n  \
             interaction.pointer.press: set $broken = true\n  \
             interaction.pointer.release: [set $broken = false, set $big = false]\n  \
             interaction.pointer.move: set $big = true\n\n  \
             thing small\n    existence.mounted: not $big\n\n    \
             thing row\n      value: $item\n      log: $log\n      structure.instance: unit\n      \
             structure.each: $items\n\n  \
             thing large\n    existence.mounted: $big\n    state.local: {{ $values: list<text> = {many} }}\n\n  \
             thing gated\n    existence.mounted: $broken ? 1 / $divisor == 0 : true\n"
        );
        let document = package("s", &[("templates/unit.dsn", &template), ("screens/s.dsn", &screen)]);
        assert!(crate::check::check_package(&document).iter().all(|d| !d.is_error()));
        document
    }

    fn same(pair: &mut [Harness; 2], work: &mut Vec<(usize, usize)>) {
        assert_eq!(pair[0].rt.things(), pair[1].rt.things());
        let mut rows = 0;
        for info in pair[0].rt.things() {
            if info.parent.is_none() {
                for name in ["log", "big"] {
                    assert_eq!(pair[0].state(info.thing, name), pair[1].state(info.thing, name));
                }
            }
            if info.template.is_some() {
                rows += 1;
                for name in ["count", "seen", "token"] {
                    assert_eq!(pair[0].state(info.thing, name), pair[1].state(info.thing, name));
                }
                for path in ["content.text.value", "input.value"] {
                    let leaf = Leaf::of(path).unwrap();
                    assert_eq!(
                        pair[0].rt.scene_leaf(&mut NoHost, info.thing, leaf),
                        pair[1].rt.scene_leaf(&mut NoHost, info.thing, leaf),
                    );
                    for h in &*pair {
                        assert!(h.rt.read_leaves_unchanged_since(info.thing, &[leaf], h.rt.mark()));
                    }
                }
                for h in &mut *pair {
                    assert_eq!(
                        h.rt.bind_source(&mut NoHost, info.thing, leaf!("input.value")),
                        BindSource::TwoWay
                    );
                }
            } else if info.name.as_ref() == "badge" {
                for h in &mut *pair {
                    assert_eq!(
                        h.rt.scene_leaf(&mut NoHost, info.thing, leaf!("geometry.size.width")),
                        Value::Number(100.0),
                    );
                    assert!(h.rt.read_leaves_unchanged_since(
                        info.thing,
                        &[leaf!("geometry.size.width")],
                        h.rt.mark(),
                    ));
                }
            }
        }
        work.push((pair[1].rt.g.len() - pair[0].rt.g.len(), rows * 2));
    }

    let mut pair = [Harness::launch(&document(false)), Harness::launch(&document(true))];
    assert_eq!(pair[0].launched.effects, pair[1].launched.effects);
    assert_eq!(pair[0].launched.follow_ups, pair[1].launched.follow_ups);
    let mut work = Vec::new();
    same(&mut pair, &mut work);
    let root = pair[0].find("screens/s.dsn#s");
    let row = pair[0].find("screens/s.dsn#s/small/row[0]");
    let token = pair[0].state(row, "token");
    let marks = pair.each_ref().map(|h| h.rt.mark());
    for (h, mark) in pair.iter_mut().zip(marks) {
        h.click(row);
        assert_eq!(h.state(row, "count"), Value::Number(1.0));
        assert_eq!(h.state(row, "seen"), Value::Number(1.0));
        assert!(!h.rt.read_leaves_unchanged_since(row, &[leaf!("content.text.value")], mark));
    }
    same(&mut pair, &mut work);
    for h in &mut pair {
        h.fire(root, "interaction.pointer.double-click", Payload::none());
        let small = h.find("screens/s.dsn#s/small");
        assert_eq!(h.rt.children(small).last(), Some(&row));
        assert_eq!(h.state(row, "token"), token);
        assert_eq!(h.state(row, "count"), Value::Number(1.0));
    }
    same(&mut pair, &mut work);
    for h in &mut pair {
        h.fire(root, "interaction.pointer.context", Payload::none());
        assert!(!h.rt.is_mounted(row));
        assert!(!h.rt.read_leaves_unchanged_since(row, &[], h.rt.mark()));
        h.fire(root, "interaction.pointer.wheel", Payload::none());
        let remounted = h.find("screens/s.dsn#s/small/row[0]");
        assert_ne!(remounted, row);
        assert_ne!(h.state(remounted, "token"), token);
        assert_eq!(h.state(remounted, "count"), Value::Number(0.0));
    }
    same(&mut pair, &mut work);
    let marks = pair.each_ref().map(|h| h.rt.mark());
    for (h, mark) in pair.iter_mut().zip(marks) {
        let gated = h.find("screens/s.dsn#s/gated");
        h.fire(root, "interaction.pointer.press", Payload::none());
        assert!(h.rt.is_mounted(gated), "a failed mounted expression retains the thing");
        assert!(!h.rt.read_leaves_unchanged_since(gated, &[], mark));
        h.fire(root, "interaction.pointer.release", Payload::none());
    }
    let errors = pair.each_mut().map(Harness::diagnostics);
    assert_eq!(errors[0], errors[1]);
    assert!(errors[0].iter().any(|d| d.starts_with("R7004")), "{errors:?}");
    same(&mut pair, &mut work);
    for h in &mut pair {
        h.click(root);
    }
    let before = pair[0].rt.things();
    let marks = pair.each_ref().map(|h| h.rt.mark());
    for (h, mark) in pair.iter_mut().zip(marks) {
        h.fire(root, "interaction.pointer.move", Payload::none());
        assert_eq!(h.rt.things(), before, "rollback restores identities and mount order");
        assert_eq!(h.state(root, "big"), Value::Boolean(true), "the initial transaction already committed");
        let row = h.find("screens/s.dsn#s/small/row[0]");
        assert!(!h.rt.read_leaves_unchanged_since(row, &[leaf!("content.text.value")], mark));
    }
    let errors = pair.each_mut().map(Harness::diagnostics);
    assert_eq!(errors[0], errors[1]);
    assert!(errors[0].iter().any(|d| d.starts_with("R7206")), "{errors:?}");
    for h in &mut pair {
        h.fire(root, "interaction.pointer.release", Payload::none());
        assert_eq!(h.state(root, "big"), Value::Boolean(false));
    }
    same(&mut pair, &mut work);
    for h in &mut pair {
        let row = h.find("screens/s.dsn#s/small/row[0]");
        h.click(row);
        assert_eq!(h.state(row, "count"), Value::Number(1.0));
        assert_eq!(h.state(row, "seen"), Value::Number(1.0));
        assert!(h.diagnostics().is_empty());
    }
    same(&mut pair, &mut work);
    assert!(
        work.iter().all(|(saved, copies)| saved == copies),
        "unwritten mounted inputs allocate no graph nodes: {work:?}",
    );
}

#[test]
fn separate_runtimes_share_fixed_schema_metadata_without_sharing_state() {
    let document = package(
        "app",
        &[(
            "screens/app.dsn",
            "thing app\n  state.local: { $count = 0 }\n  interaction.pointer.click: increment $count\n",
        )],
    );
    let mut first = Harness::launch(&document);
    let mut second = Harness::launch(&document);
    let a = first.find("screens/app.dsn#app");
    let b = second.find("screens/app.dsn#app");
    let (Value::Record(before), Value::Record(other)) =
        (first.leaf(a, "scroll.offset"), second.leaf(b, "scroll.offset"))
    else {
        panic!("schema points")
    };
    assert!(Rc::ptr_eq(&before, &other));
    first.click(a);
    assert_eq!(first.state(a, "count"), Value::Number(1.0));
    assert_eq!(second.state(b, "count"), Value::Number(0.0));
    assert!(first.diagnostics().is_empty());
    assert!(second.diagnostics().is_empty());
}

#[test]
fn immutable_schema_catalogues_are_shared_across_runtimes() {
    let document = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $count = 0 }\n  interaction.pointer.click: increment $count\n  \
             state.derived: { $entries = self.data.schema.entries, $codes = self.data.schema.diagnostics, \
             $size = self.geometry.size.intrinsic, $width = self.responsive.viewport.width }\n",
        )],
    );
    let mut first = Harness::launch(&document);
    let mut second = Harness::launch(&document);
    let a = first.find("screens/s.dsn#s");
    let b = second.find("screens/s.dsn#s");
    let (Value::List(entries), Value::List(other_entries)) =
        (first.state(a, "entries"), second.state(b, "entries"))
    else {
        panic!("schema entries")
    };
    assert!(crate::value::List::ptr_eq(&entries, &other_entries));
    assert_eq!(
        Value::List(entries),
        Value::list(crate::schema::entries().iter().map(globals::schema_entry).collect())
    );
    let (Value::List(codes), Value::List(other_codes)) = (first.state(a, "codes"), second.state(b, "codes"))
    else {
        panic!("diagnostic registry")
    };
    assert!(crate::value::List::ptr_eq(&codes, &other_codes));
    let expected_codes = crate::diag::registry()
        .iter()
        .map(|info| {
            record(&[
                ("code", Value::text(info.code)),
                (
                    "severity",
                    Value::symbol(match info.severity {
                        crate::diag::Severity::Error => "error",
                        crate::diag::Severity::Warning => "warning",
                    }),
                ),
                ("message", Value::text(info.meaning)),
                ("since", Value::text("1.0")),
            ])
        })
        .collect();
    assert_eq!(Value::List(codes), Value::list(expected_codes));
    let (Value::Record(size), Value::Record(other_size)) = (first.state(a, "size"), second.state(b, "size"))
    else {
        panic!("intrinsic size")
    };
    assert!(Rc::ptr_eq(&size, &other_size));
    let default_size =
        crate::syntax::parse_expr(crate::schema::readout("geometry.size.intrinsic").unwrap().default)
            .unwrap();
    assert_eq!(Value::Record(size), default_size);

    first.click(a);
    assert_eq!(first.state(a, "count"), Value::Number(1.0));
    assert_eq!(second.state(b, "count"), Value::Number(0.0));
    let measured = record(&[("width", Value::Number(9.0)), ("height", Value::Number(7.0))]);
    first.rt.begin_task(&mut *first.host, TaskKind::Layout, 2_000.0);
    assert!(first.rt.set_readout(&mut *first.host, a, "geometry.size.intrinsic", measured.clone()));
    first.rt.end_task(&mut *first.host);
    assert_eq!(first.state(a, "size"), measured);
    assert_eq!(second.state(b, "size"), default_size);
    let mut environment = globals::default_environment();
    let original_width = environment.viewport.width;
    environment.viewport.width += 100.0;
    let update = EnvironmentUpdate { viewport: Some(environment.viewport), ..Default::default() };
    first.rt.environment_task(&mut *first.host, 3_000.0, &update);
    assert_eq!(first.state(a, "width"), Value::Number(original_width + 100.0));
    assert_eq!(second.state(b, "width"), Value::Number(original_width));
    assert!(first.diagnostics().is_empty());
    assert!(second.diagnostics().is_empty());
}

/// Sparse maintenance keeps the full traversal's state, order, lifecycle
/// and rollback behavior while visiting only parents with changed inputs.
#[test]
fn maintenance_visits_only_dirty_parent_paths() {
    fn same(pair: &mut [Harness; 2]) {
        assert_eq!(pair[0].rt.things(), pair[1].rt.things());
        let root = pair[0].find("screens/s.dsn#s");
        for name in [
            "items", "log", "big", "broken", "cascade", "later", "siblings", "before", "after", "probe",
            "text",
        ] {
            assert_eq!(pair[0].state(root, name), pair[1].state(root, name), "${name}");
        }
        for info in pair[0].rt.things() {
            if info.template.is_some() {
                for name in ["count", "seen", "token"] {
                    assert_eq!(pair[0].state(info.thing, name), pair[1].state(info.thing, name));
                }
            }
            for path in ["content.text.value", "geometry.size.width"] {
                assert_eq!(pair[0].leaf(info.thing, path), pair[1].leaf(info.thing, path));
            }
        }
    }

    fn fire(pair: &mut [Harness; 2], target: ThingRef, event: &str) -> [usize; 2] {
        let mut results = Vec::new();
        let work = std::array::from_fn(|index| {
            mount::force_full_maintenance(index == 1);
            mount::take_maintenance_visits();
            results.push(pair[index].fire(target, event, Payload::none()));
            let visits = mount::take_maintenance_visits();
            mount::force_full_maintenance(false);
            visits
        });
        assert_eq!(results[0], results[1], "dispatch, effects and follow-up transactions");
        same(pair);
        work
    }

    let template = r#"thing unit
  structure.template: true
  structure.parameters: { $value: text, $position: number, $live: boolean, $log: bind list<text> }
  existence.mounted: $live
  state.local: { $count = 0, $seen = 0, $token: text = uid() }
  logic.when($count, changes): increment $seen
  lifecycle.create: add "create {$value} {$position}" to $log
  lifecycle.mount: [add "mount {$value} {$position}" to $log, focus self, emit ready]
  events.custom: [ready]
  events.on.ready: add "ready {$value} {$position}" to $log
  lifecycle.destroy: add "destroy {$value} {$position}" to $log
  interaction.pointer.click: [increment $count, stop]
  content.text.value: "{$value}:{$position}:{$count}"

  thing badge
    geometry.size.width: 100
"#;
    let grow = vec!["set $text = \"{$text}{$text}\""; 20].join(",\n    ");
    let many = format!("[{}]", vec!["$text"; 100].join(", "));
    let screen = r#"thing s
  structure.screen: true
  navigation.transition: instant
  state.local: {
    $items: list<Row> = [{ id: "a", label: "A", show: true }, { id: "b", label: "B", show: true }],
    $log: list<text> = [], $big = false, $broken = false, $divisor = 0, $text = "x",
    $cascade = false, $later: list<number> = [], $siblings: list<text> = [],
    $before = 0, $after = 0, $probe = 0,
  }
  interaction.pointer.double-click: set $items = reverse($items)
  interaction.pointer.context: set $items = [
    { id: "c", label: "C", show: true },
    { id: "a", label: "A2", show: false },
    { id: "b", label: "B2", show: true },
  ]
  interaction.pointer.press: set $items = [{ id: "a", label: "A", show: true }, { id: "b", label: "B", show: true }]
  interaction.pointer.release: [set $broken = false, set $big = false]
  interaction.pointer.move: set $big = true
  interaction.pointer.wheel: set $broken = true

  thing quiet
    structure.each: range(64)

    thing inner
      thing leaf

  thing small
    existence.mounted: not $big

    thing row
      value: $row.label
      position: $index
      live: $row.show
      log: $log
      structure.instance: unit
      structure.each: $items as $row, $index key $row.id

  thing large
    existence.mounted: $big
    state.local: { $values: list<text> = MANY }

  thing gated
    existence.mounted: $broken ? 1 / $divisor == 0 : true

  thing early
    thing trigger
      existence.mounted: $cascade
      lifecycle.create: [add "create early" to $log, set $later = [1, 2], set $siblings = ["new"]]
      lifecycle.mount: [add "mount early" to $log, emit ready]
      events.custom: [ready]
      events.on.ready: add "ready early" to $log

  thing late
    thing branch
      thing row
        structure.each: $later
        lifecycle.create: add "create later {$item}" to $log
        lifecycle.mount: add "mount later {$item}" to $log

  thing sibling
    structure.each: $siblings
    lifecycle.create: add "create sibling {$item}" to $log
    lifecycle.mount: add "mount sibling {$item}" to $log

  thing grow
    interaction.pointer.click: [GROW, stop]

  thing cascade
    interaction.pointer.click: [set $cascade = true, stop]

  thing errors
    interaction.pointer.click: [set $before = 1, set $probe = 1 / $divisor, set $after = 1, stop]

  thing visit
    interaction.pointer.click: [navigate other, stop]
"#
        .replace("GROW", &grow)
        .replace("MANY", &many);
    let document = package(
        "s",
        &[
            ("types.dsn", "type Row key id\n  id: text\n  label: text\n  show: boolean\n"),
            ("templates/unit.dsn", template),
            ("screens/s.dsn", &screen),
            (
                "screens/other.dsn",
                "thing other\n  structure.screen: true\n  navigation.transition: instant\n  interaction.pointer.click: navigate back\n\n  thing child\n",
            ),
        ],
    );
    let diagnostics = crate::check::check_package(&document);
    assert!(diagnostics.iter().all(|d| !d.is_error()), "{diagnostics:#?}");
    mount::force_full_maintenance(false);
    let first = Harness::launch(&document);
    mount::force_full_maintenance(true);
    let second = Harness::launch(&document);
    mount::force_full_maintenance(false);
    let mut pair = [first, second];
    assert_eq!(pair[0].launched, pair[1].launched);
    assert!(!pair[0].launched.effects.is_empty(), "lifecycle focus effects are observed");
    same(&mut pair);
    let root = pair[0].find("screens/s.dsn#s");
    assert_eq!(
        pair[0].state(root, "log"),
        texts(&["create A 0", "mount A 0", "create B 1", "mount B 1", "ready A 0", "ready B 1"])
    );
    let original = pair[0].find("screens/s.dsn#s/small/row[\"a\"]");
    let kept = pair[0].find("screens/s.dsn#s/small/row[\"b\"]");
    let token = pair[0].state(kept, "token");
    fire(&mut pair, kept, "interaction.pointer.click");
    assert_eq!(pair[0].state(kept, "count"), Value::Number(1.0));
    assert_eq!(pair[0].state(kept, "seen"), Value::Number(1.0));

    let mut work = Vec::new();
    work.push(fire(&mut pair, root, "interaction.pointer.double-click"));
    let small = pair[0].find("screens/s.dsn#s/small");
    assert_eq!(pair[0].rt.children(small), [kept, original]);
    assert_eq!(pair[0].leaf(kept, "content.text.value"), Value::text("B:0:1"));
    work.push(fire(&mut pair, root, "interaction.pointer.context"));
    assert!(!pair[0].rt.is_mounted(original), "mounted sees the retained copy's new item");
    assert!(pair[0].rt.is_mounted(kept));
    assert_eq!(pair[0].leaf(kept, "content.text.value"), Value::text("B2:2:1"));
    assert_eq!(pair[0].state(kept, "token"), token);
    let added = pair[0].find("screens/s.dsn#s/small/row[\"c\"]");
    work.push(fire(&mut pair, root, "interaction.pointer.press"));
    assert!(!pair[0].rt.is_mounted(added));
    let remounted = pair[0].find("screens/s.dsn#s/small/row[\"a\"]");
    assert_ne!(remounted, original);
    assert_eq!(pair[0].state(remounted, "count"), Value::Number(0.0));
    assert_eq!(pair[0].state(kept, "count"), Value::Number(1.0));

    // Lifecycle writes during the earlier parent dirty a later descendant
    // and a sibling at the already visited ancestor. Both settle normally.
    let Value::List(before_log) = pair[0].state(root, "log") else { panic!() };
    let cascade = pair[0].find("screens/s.dsn#s/cascade");
    fire(&mut pair, cascade, "interaction.pointer.click");
    let Value::List(log) = pair[0].state(root, "log") else { panic!() };
    assert_eq!(
        &log[before_log.len()..],
        &[
            "create early",
            "mount early",
            "ready early",
            "create sibling new",
            "mount sibling new",
            "create later 1",
            "mount later 1",
            "create later 2",
            "mount later 2",
        ]
        .map(Value::text),
        "parent reconciliation precedes the current descendant order",
    );
    for identity in [
        "screens/s.dsn#s/late/branch/row[1]",
        "screens/s.dsn#s/late/branch/row[2]",
        "screens/s.dsn#s/sibling[\"new\"]",
    ] {
        assert!(pair[0].rt.find(identity).is_some());
    }

    let errors = pair[0].find("screens/s.dsn#s/errors");
    fire(&mut pair, errors, "interaction.pointer.click");
    assert_eq!(
        pair[0].state(root, "before"),
        Value::Number(0.0),
        "the failed handler rolls back its earlier write"
    );
    assert_eq!(
        pair[0].state(root, "after"),
        Value::Number(0.0),
        "the failed action stops before its successor"
    );
    fire(&mut pair, root, "interaction.pointer.wheel");
    assert!(pair[0].rt.find("screens/s.dsn#s/gated").is_some(), "failed mounted input retains its copy");
    fire(&mut pair, root, "interaction.pointer.release");
    let diagnostics = pair.each_mut().map(Harness::diagnostics);
    assert_eq!(diagnostics[0], diagnostics[1]);
    assert!(diagnostics[0].iter().any(|d| d.starts_with("R7004")), "{diagnostics:?}");

    let grow = pair[0].find("screens/s.dsn#s/grow");
    fire(&mut pair, grow, "interaction.pointer.click");
    let before = pair[0].rt.things();
    let before_log = pair[0].state(root, "log");
    fire(&mut pair, root, "interaction.pointer.move");
    assert_eq!(pair[0].rt.things(), before, "rollback restores generations and mount order");
    assert_eq!(pair[0].state(root, "log"), before_log, "rolled-back lifecycle writes disappear");
    assert_eq!(pair[0].state(root, "big"), Value::Boolean(true), "the input transaction already committed");
    let diagnostics = pair.each_mut().map(Harness::diagnostics);
    assert_eq!(diagnostics[0], diagnostics[1]);
    assert!(diagnostics[0].iter().any(|d| d.starts_with("R7206")), "{diagnostics:?}");
    fire(&mut pair, root, "interaction.pointer.release");
    fire(&mut pair, kept, "interaction.pointer.click");
    assert_eq!(pair[0].state(kept, "count"), Value::Number(2.0));
    assert_eq!(pair[0].state(kept, "seen"), Value::Number(2.0), "revived watchers retain their baseline");

    let visit = pair[0].find("screens/s.dsn#s/visit");
    fire(&mut pair, visit, "interaction.pointer.click");
    let destination = pair[0].find("screens/other.dsn#other");
    fire(&mut pair, destination, "interaction.pointer.click");
    assert!(!pair[0].rt.is_mounted(destination));
    assert!(pair[0].rt.is_mounted(kept));
    let diagnostics = pair.each_mut().map(Harness::diagnostics);
    assert_eq!(diagnostics[0], diagnostics[1]);
    assert!(diagnostics[0].is_empty(), "{diagnostics:?}");

    // This is the only resource assertion. The unchanged old traversal
    // passes every semantic assertion above and visits the quiet forest.
    assert_eq!(
        work.iter().map(|pair| pair[0]).collect::<Vec<_>>(),
        [1, 1, 1],
        "only the dirty physical parent is reconciled: {work:?}",
    );
    assert!(work.iter().all(|pair| pair[1] >= 128), "the full oracle traverses the quiet forest: {work:?}");
}
