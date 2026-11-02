//! Rules of spec 03, 06 and 07 on small packages.

use super::*;
use crate::leaf;
use crate::value::Record;

fn codes(h: &mut Harness) -> Vec<String> {
    h.diagnostics().into_iter().map(|d| d.split(' ').next().unwrap_or("").to_string()).collect()
}

#[test]
fn lifecycle_order_is_create_down_mount_up_destroy_up() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.double-click: set $open = false\n  \
             lifecycle.create: add \"create s\" to $log\n  lifecycle.mount: add \"mount s\" to $log\n  \
             state.local: { $log: list<text> = [], $open = true }\n\n  thing a\n    existence.mounted: $open\n    \
             lifecycle.create: add \"create a\" to $log\n    lifecycle.destroy: add \"destroy a\" to $log\n    \
             lifecycle.mount: add \"mount a\" to $log\n\n    thing b\n      \
             lifecycle.create: add \"create b\" to $log\n      lifecycle.destroy: add \"destroy b\" to $log\n      \
             lifecycle.mount: add \"mount b\" to $log\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(
        h.state(s, "log"),
        texts(&["create s", "create a", "create b", "mount b", "mount a", "mount s"])
    );
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    let Value::List(log) = h.state(s, "log") else { panic!() };
    assert_eq!(&log[6..], &[Value::text("destroy b"), Value::text("destroy a")]);
    assert!(h.diagnostics().is_empty());
}

/// 07 §8.1 item 2.2, §8.4: the children that go unmount in child order,
/// whether their key left the source or their `existence.mounted` turned
/// false.
#[test]
fn departing_siblings_unmount_in_child_order() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: [\n    set $open = false,\n    set $hidden = \"w\",\n    \
             set $items = [\"w\", \"x\"],\n  ]\n  \
             state.local: {\n    $log: list<text> = [],\n    $open = true,\n    $hidden = \"\",\n    \
             $items: list<text> = [\"w\", \"x\", \"y\"],\n  }\n\n  \
             thing a\n    existence.mounted: $open\n    lifecycle.destroy: add \"a\" to $log\n\n  \
             thing row\n    existence.mounted: $item != $hidden\n    \
             lifecycle.destroy: add $item to $log\n    structure.each: $items\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    assert_eq!(h.state(s, "log"), texts(&["a", "w", "y"]));
    let rows: Vec<Rc<str>> =
        h.rt.children(s).iter().filter_map(|r| h.rt.info(*r)).map(|i| i.identity).collect();
    assert_eq!(rows, [Rc::from("screens/s.dsn#s/row[\"x\"]")]);
    assert!(h.diagnostics().is_empty());
}

#[test]
fn names_find_copies_by_key_and_ids_by_distance() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: set $picked = @row[\"b\"].identity.id\n  \
             interaction.pointer.double-click: set $near = @{\"x\"}.identity.name\n  \
             state.local: { $near: text? , $picked: text? }\n\n  thing row\n    identity.id: \"row-{$item}\"\n    \
             structure.each: [\"a\", \"b\"]\n\n  thing left\n    identity.id: \"x\"\n\n  thing right\n    \
             identity.id: \"x\"\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    assert_eq!(h.state(s, "picked"), Value::text("row-b"));
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(s, "near"), Value::text("left"), "a tie goes to tree order");
    assert_eq!(codes(&mut h), ["R7001"]);
}

#[test]
fn a_watcher_loop_stops_at_the_follow_up_budget() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: increment $n\n  state.local: { $n = 0 }\n  \
             logic.when($n, changes): increment $n\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let (_, result) = h.click(s);
    assert_eq!(result.follow_ups, 100);
    assert_eq!(h.state(s, "n"), Value::Number(101.0));
    assert_eq!(codes(&mut h), ["R7202"]);
    // The next task starts with a fresh budget and a watcher whose baseline
    // kept its last value.
    let (_, result) = h.click(s);
    assert_eq!(result.follow_ups, 100);
}

/// Actions that double `$t` twenty times: a text of 2^20 code points,
/// 2^20 + 1 cells (07 §16).
fn grow_text() -> String {
    vec!["set $t = \"{$t}{$t}\""; 20].join(",\n    ")
}

/// A list holding `$t` `count` times; a value held twice counts twice.
fn texts_of_t(count: usize) -> String {
    format!("[{}]", vec!["$t"; count].join(", "))
}

/// 07 §4.2 item 2, §16: every commit checks LIVE_CELLS; a transaction that
/// passes it rolls back whole (R7206) and the task goes on.
#[test]
fn a_transaction_past_the_live_state_limit_rolls_back() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            &format!(
                "thing s\n  interaction.pointer.click: [\n    set $n = 1,\n    {},\n    set $m = {},\n  ]\n  \
                 interaction.pointer.double-click: [\n    set $n = 2,\n    set $m = {},\n  ]\n  \
                 state.local: {{ $n = 0, $t = \"x\", $m: list<text> = [] }}\n",
                grow_text(),
                texts_of_t(94),
                texts_of_t(95),
            ),
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    // 1 + (2^20 + 1) + (1 + 94 (2^20 + 1)) = 99,614,817 cells: at most
    // LIVE_CELLS.
    h.click(s);
    assert_eq!(h.state(s, "n"), Value::Number(1.0));
    let Value::List(m) = h.state(s, "m") else { panic!() };
    assert_eq!(m.len(), 94);
    assert!(h.diagnostics().is_empty());
    // One more item is 100,663,394 cells.
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(s, "n"), Value::Number(1.0), "the whole transaction rolled back");
    let Value::List(m) = h.state(s, "m") else { panic!() };
    assert_eq!(m.len(), 94);
    assert_eq!(codes(&mut h), ["R7206"]);
}

/// 07 §4.2 item 2, §8: a maintenance past LIVE_CELLS rolls back whole: what
/// it mounted goes, what it unmounted comes back with its state, and its
/// lifecycle values' writes are undone. Its inputs stay dirty, so the next
/// check points try again until the follow-up budget runs out (§3.4).
#[test]
fn a_maintenance_past_the_live_state_limit_rolls_back() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            &format!(
                "thing s\n  interaction.pointer.click: [\n    {},\n  ]\n  \
                 interaction.pointer.double-click: set $big = true\n  \
                 state.local: {{ $big = false, $log: list<text> = [], $t = \"x\" }}\n\n  \
                 thing small\n    existence.mounted: not $big\n    interaction.pointer.click: [\n      \
                 increment $k,\n      stop,\n    ]\n    \
                 lifecycle.destroy: add \"destroy small\" to $log\n    state.local: {{ $k = 0 }}\n\n    \
                 thing inner\n      lifecycle.destroy: add \"destroy inner\" to $log\n\n  \
                 thing large\n    existence.mounted: $big\n    lifecycle.mount: add \"mount large\" to $log\n    \
                 state.local: {{ $m: list<text> = {} }}\n",
                grow_text(),
                texts_of_t(100),
            ),
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let small = h.find("screens/s.dsn#s/small");
    h.click(small);
    h.click(s);
    assert!(h.diagnostics().is_empty());
    let before = h.rt.things();
    let (_, result) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(s, "big"), Value::Boolean(true), "the initial transaction committed");
    assert_eq!(h.rt.things(), before, "the same things, with the same identities and mount order");
    assert!(h.rt.is_mounted(small));
    assert_eq!(h.state(small, "k"), Value::Number(1.0));
    assert_eq!(h.state(s, "log"), texts(&[]));
    assert_eq!(result.follow_ups, 100);
    assert_eq!(codes(&mut h), ["R7206", "R7202"]);
    // The kept thing still works.
    h.click(small);
    assert_eq!(h.state(small, "k"), Value::Number(2.0));
}

/// 07 §4.2 item 2: an instance a rolled back maintenance unmounted comes
/// back whole: its arguments, its own `bind` cell, its watchers and its
/// `each` copies keep working once the structure can settle again. Until
/// then every check point runs the maintenance first (§3.2 item 2).
#[test]
fn an_instance_comes_back_whole_from_a_rolled_back_maintenance() {
    let package = package(
        "s",
        &[
            (
                "templates/card.dsn",
                "thing card\n  interaction.pointer.click: [\n    increment $count,\n    stop,\n  ]\n  \
                 logic.when($count, changes): increment $seen\n  state.local: { $seen = 0 }\n  \
                 structure.parameters: { $count: bind number = 0, $label: text }\n  \
                 structure.template: true\n\n  thing row\n    content.text.value: $label\n    \
                 structure.each: [$label, \"q\"]\n",
            ),
            (
                "screens/s.dsn",
                &format!(
                    "thing s\n  interaction.pointer.click: [\n    {},\n  ]\n  \
                     interaction.pointer.double-click: set $big = true\n  \
                     interaction.pointer.context: [\n    set $big = false,\n    set $name = \"b\",\n  ]\n  \
                     state.local: {{ $big = false, $name = \"a\", $t = \"x\" }}\n\n  \
                     thing card\n    existence.mounted: not $big\n    label: $name\n    \
                     structure.instance: card\n\n  \
                     thing large\n    existence.mounted: $big\n    state.local: {{ $m: list<text> = {} }}\n",
                    grow_text(),
                    texts_of_t(100),
                ),
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let card = h.find("screens/s.dsn#s/card");
    h.click(card);
    h.click(s);
    assert_eq!(h.state(card, "count"), Value::Number(1.0));
    assert_eq!(h.state(card, "seen"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(codes(&mut h), ["R7206", "R7202"]);
    assert!(h.rt.is_mounted(card));
    assert_eq!(h.state(card, "count"), Value::Number(1.0), "its own `bind` cell");
    h.fire(s, "interaction.pointer.context", Payload::none());
    assert!(h.diagnostics().is_empty());
    let row = h.find("screens/s.dsn#s/card/.row[\"b\"]");
    assert_eq!(h.leaf(row, "content.text.value"), Value::text("b"), "its argument and its copies");
    assert!(h.rt.find("screens/s.dsn#s/card/.row[\"a\"]").is_none());
    h.click(card);
    assert_eq!(h.state(card, "count"), Value::Number(2.0));
    assert_eq!(h.state(card, "seen"), Value::Number(2.0), "its watcher");
    assert!(h.diagnostics().is_empty());
}

/// 07 §4.2 item 2, §11, §15 item 2: a launch whose entry screen would
/// start past LIVE_CELLS rolls back and leaves nothing mounted.
#[test]
fn a_launch_past_the_live_state_limit_mounts_nothing() {
    let doubled: Vec<String> =
        (1..=20).map(|i| format!("$t{i} = \"{{$t{}}}{{$t{}}}\"", i - 1, i - 1)).collect();
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            &format!(
                "thing s\n  state.local: {{\n    $t0 = \"x\",\n    {},\n    $m: list<text> = {},\n  }}\n",
                doubled.join(",\n    "),
                texts_of_t(100).replace("$t", "$t20"),
            ),
        )],
    );
    let mut h = Harness::launch(&package);
    assert_eq!(h.rt.root(), None);
    assert!(h.rt.things().is_empty());
    assert_eq!(codes(&mut h), ["R7206"]);
}

/// 07 §4.2 item 2, §6.4: a watcher run is a transaction of its own.
#[test]
fn a_watcher_run_past_the_live_state_limit_rolls_back() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            &format!(
                "thing s\n  interaction.pointer.click: [\n    {},\n    set $go = true,\n  ]\n  \
                 logic.when($go, changes): [\n    set $ran = true,\n    set $m = {},\n  ]\n  \
                 state.local: {{ $go = false, $ran = false, $t = \"x\", $m: list<text> = [] }}\n",
                grow_text(),
                texts_of_t(100),
            ),
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    assert_eq!(h.state(s, "go"), Value::Boolean(true));
    assert_eq!(h.state(s, "ran"), Value::Boolean(false));
    assert_eq!(h.state(s, "m"), Value::list(Vec::new()));
    assert_eq!(codes(&mut h), ["R7206"]);
}

#[test]
fn emits_deeper_than_the_limit_are_dropped() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: emit ping\n  events.on.ping: [\n    increment $n,\n    \
             emit ping,\n  ]\n  events.custom: [ping]\n  state.local: { $n = 0 }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    assert_eq!(h.state(s, "n"), Value::Number(32.0));
    assert_eq!(codes(&mut h), ["R7203"]);
}

#[test]
fn recursion_stops_at_the_depth_limit() {
    let package = package(
        "s",
        &[
            (
                "templates/nest.dsn",
                "thing nest\n  structure.template: true\n\n  thing inner\n    structure.instance: nest\n    \
                 structure.each: [1]\n",
            ),
            ("screens/s.dsn", "thing s\n  thing top\n    structure.instance: nest\n"),
        ],
    );
    let mut h = Harness::launch(&package);
    let nests = h.rt.things().iter().filter(|t| t.template.as_deref() == Some("nest")).count();
    assert_eq!(nests, 64);
    assert_eq!(codes(&mut h), ["R7204"]);
}

/// 07 §8.7: a template that recurses through four plain things reaches
/// THING_DEPTH long before RECURSION_DEPTH. The thing that would be deeper
/// is not mounted, and neither is its subtree.
#[test]
fn things_deeper_than_the_depth_limit_are_not_mounted() {
    let package = package(
        "s",
        &[
            (
                "templates/nest.dsn",
                "thing nest\n  structure.template: true\n\n  thing a\n    thing b\n      thing c\n        \
                 thing d\n          thing inner\n            structure.instance: nest\n            \
                 structure.each: [1]\n",
            ),
            ("screens/s.dsn", "thing s\n  thing top\n    structure.instance: nest\n"),
        ],
    );
    let mut h = Harness::launch(&package);
    let things = h.rt.things();
    let depth = |thing: ThingRef| std::iter::successors(h.rt.parent(thing), |&p| h.rt.parent(p)).count();
    let deepest = things.iter().map(|t| t.thing).max_by_key(|&t| depth(t)).unwrap();
    // One thing per depth: the screen root, then five per instance of
    // `nest` (the instance, a, b, c and d).
    assert_eq!(things.len(), THING_DEPTH + 1);
    assert_eq!(depth(deepest), THING_DEPTH);
    let nests = things.iter().filter(|t| t.template.as_deref() == Some("nest")).count();
    assert_eq!(nests, 52);
    assert_eq!(h.rt.info(deepest).unwrap().template.as_deref(), Some("nest"));
    assert!(h.rt.children(deepest).is_empty(), "its `a` would be deeper than the limit");
    assert_eq!(codes(&mut h), ["R7214"]);
}

#[test]
fn a_duplicate_key_mounts_only_the_first_item() {
    let package = package(
        "s",
        &[("screens/s.dsn", "thing s\n  thing row\n    structure.each: [\"a\", \"b\", \"a\"]\n")],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.rt.children(s).len(), 2);
    assert_eq!(codes(&mut h), ["R7003"]);
}

fn child_identities(h: &Harness, parent: ThingRef) -> Vec<String> {
    h.rt.children(parent).iter().filter_map(|r| h.rt.info(*r)).map(|i| i.identity.to_string()).collect()
}

/// 07 §9 items 1–2: keys compare deeply, so records with the same entries
/// in another order are one key, and every later item with a key already
/// seen stays unmounted; R7003 names the first repeat as it is written.
#[test]
fn keys_that_are_deeply_equal_mount_the_first_item_only() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: set $items = [1, 3, 2, 3, 4]\n  \
             state.local: {\n    $items: list<number> = [3, 1, 3, 2, 1],\n    \
             $loose: any = [{ x: 1, y: 2 }, { x: 2 }, { y: 2, x: 1 }],\n  }\n\n  \
             thing row\n    structure.each: $items\n\n  thing bare\n    structure.each: $loose\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let rows = |h: &Harness| child_identities(h, s);
    assert_eq!(
        rows(&h),
        [
            "screens/s.dsn#s/row[3]",
            "screens/s.dsn#s/row[1]",
            "screens/s.dsn#s/row[2]",
            "screens/s.dsn#s/bare[{ x%3A 1, y%3A 2 }]",
            "screens/s.dsn#s/bare[{ x%3A 2 }]",
        ]
    );
    let diagnostics = h.diagnostics();
    let repeated: Vec<&String> = diagnostics.iter().filter(|d| d.starts_with("R7003")).collect();
    assert_eq!(
        repeated,
        [
            "R7003 screens/s.dsn#s/row: The `each` key 3 appears twice; later items are not mounted.",
            "R7003 screens/s.dsn#s/bare: The `each` key { y: 2, x: 1 } appears twice; later items are \
             not mounted.",
        ]
    );
    let three = h.find("screens/s.dsn#s/row[3]");
    h.click(s);
    assert_eq!(
        &rows(&h)[..4],
        ["row[1]", "row[3]", "row[2]", "row[4]"].map(|r| format!("screens/s.dsn#s/{r}"))
    );
    assert!(h.rt.is_mounted(three), "the kept copy moved");
    assert_eq!(codes(&mut h), ["R7003"]);
}

/// 07 §9 item 3, §8.1 item 2.2: after a change of the source, kept copies
/// keep their things and state in the new order, departing copies unmount
/// in their old order and new ones mount in the new order.
#[test]
fn copies_follow_their_keys_through_moves_removals_and_additions() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: set $items = [\"e\", \"d\", \"f\", \"b\"]\n  \
             state.local: { $items: list<text> = [\"a\", \"b\", \"c\", \"d\"], $log: list<text> = [] }\n\n  \
             thing row\n    interaction.pointer.click: increment $n\n    \
             lifecycle.destroy: add \"destroy {$item}\" to $log\n    \
             lifecycle.mount: add \"mount {$item}\" to $log\n    state.local: { $n = 0 }\n    \
             structure.each: $items\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let row = |h: &Harness, key: &str| h.find(&format!("screens/s.dsn#s/row[\"{key}\"]"));
    let (b, d) = (row(&h, "b"), row(&h, "d"));
    h.click(b);
    h.click(d);
    h.click(d);
    h.click(s);
    let keys = ["e", "d", "f", "b"];
    assert_eq!(child_identities(&h, s), keys.map(|k| format!("screens/s.dsn#s/row[\"{k}\"]")));
    assert_eq!((row(&h, "b"), row(&h, "d")), (b, d), "kept copies keep their things");
    assert_eq!((h.state(b, "n"), h.state(d, "n")), (Value::Number(1.0), Value::Number(2.0)));
    let e = row(&h, "e");
    assert_eq!(h.state(e, "n"), Value::Number(0.0));
    let Value::List(log) = h.state(s, "log") else { panic!() };
    let changes = ["destroy a", "destroy c", "mount e", "mount f"].map(Value::text);
    assert_eq!(&log[4..], &changes[..]);
    assert!(h.diagnostics().is_empty());
}

/// 07 §9 items 3–5 on a longer list: a reversal moves every copy, a
/// filter and an append in one task remove and add copies, and a key
/// rename in the same task as a move keeps the renamed copy.
#[test]
fn a_long_list_reorders_by_key() {
    let package = package(
        "s",
        &[
            ("types.dsn", "type Item key id\n  id: number\n"),
            (
                "screens/s.dsn",
                "thing s\n  interaction.pointer.click: set $items = reverse($items)\n  \
                 interaction.pointer.double-click: set $items = concat(filter($items, $x -> $x.id < 150), \
                 [{ id: 1000 }, { id: 1001 }])\n  \
                 interaction.pointer.context: [\n    set $items[id: 7].id = 2000,\n    \
                 set $items = reverse($items),\n  ]\n  \
                 state.local: { $items: list<Item> = map(range(300), $i -> { id: $i }) }\n\n  \
                 thing row\n    state.local: { $first = $item.id }\n    structure.each: $items as $item\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let identity = |id: i64| format!("screens/s.dsn#s/row[{id}]");
    let things: Vec<ThingRef> = h.rt.children(s);
    assert_eq!(child_identities(&h, s), (0..300).map(identity).collect::<Vec<_>>());
    h.click(s);
    assert_eq!(child_identities(&h, s), (0..300).rev().map(identity).collect::<Vec<_>>());
    assert_eq!(h.rt.children(s), things.iter().rev().copied().collect::<Vec<_>>(), "moved, not remounted");
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    let expected: Vec<String> = (0..150).rev().chain([1000, 1001]).map(identity).collect();
    assert_eq!(child_identities(&h, s), expected);
    assert_eq!(&h.rt.children(s)[..150], &things[..150].iter().rev().copied().collect::<Vec<_>>()[..]);
    h.fire(s, "interaction.pointer.context", Payload::none());
    let expected: Vec<String> = [1001, 1000]
        .into_iter()
        .chain((0..150).map(|id| if id == 7 { 2000 } else { id }))
        .map(identity)
        .collect();
    assert_eq!(child_identities(&h, s), expected);
    let renamed = h.find(&identity(2000));
    assert_eq!(renamed, things[7], "the renamed copy keeps its thing");
    assert_eq!(h.state(renamed, "first"), Value::Number(7.0), "and its state");
    assert!(h.diagnostics().is_empty());
}

#[test]
fn derived_children_follow_kept_copies_order() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $items: list<text> = [\"a\", \"b\", \"c\"] }\n  \
             state.derived: { $children = self.structure.children }\n  \
             interaction.pointer.click: set $items = reverse($items)\n\n  \
             thing row\n    structure.each: $items\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let root = h.rt.root().unwrap();
    let original = h.rt.children(root);
    assert_eq!(h.state(root, "children"), Value::list(original.iter().copied().map(Value::Thing).collect()));
    h.click(root);
    assert_eq!(h.rt.children(root), original.iter().rev().copied().collect::<Vec<_>>());
    assert_eq!(
        h.state(root, "children"),
        Value::list(original.into_iter().rev().map(Value::Thing).collect()),
        "a derived structure read retained the old sibling order",
    );
    assert!(h.diagnostics().is_empty());
}

#[test]
fn a_failing_default_without_a_zero_value_does_not_mount() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $list: list<symbol> = [] }\n\n  thing broken\n    \
             state.local: { $s: symbol = $list[0] }\n\n  thing fine\n    state.local: { $t: text = $list[0] }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    assert!(h.rt.find("screens/s.dsn#s/broken").is_none());
    let fine = h.find("screens/s.dsn#s/fine");
    assert_eq!(h.state(fine, "t"), Value::text(""), "a zero value replaces a failed default");
    let codes = codes(&mut h);
    assert!(codes.contains(&"R7013".to_string()), "{codes:?}");
}

#[test]
fn unstorable_values_and_the_quota_are_reported() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: set $any = self\n  \
             interaction.pointer.double-click: set $big = \"xy\"\n  state.local: { $any: any, $big = \"\" }\n  \
             state.persistence: { $any key \"any\", $big key \"big\" }\n",
        )],
    );
    // Another entry already fills the quota to its last byte.
    let filler = vec![([9u8; 32], vec![b' '; persist::QUOTA - 2 * persist::ADDRESS_BYTES])];
    let mut h = Harness::launch_with(&package, filler);
    let s = h.find("screens/s.dsn#s");
    let (_, result) = h.click(s);
    assert!(result.effects.is_empty());
    assert_eq!(codes(&mut h), ["R7014"]);
    let (_, result) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert!(result.effects.is_empty());
    assert_eq!(codes(&mut h), ["R7207"]);
    assert_eq!(h.state(s, "big"), Value::text("xy"), "the cell keeps the new value");
}

#[test]
fn fill_things_mount_under_their_placeholders() {
    let package = package(
        "s",
        &[
            (
                "templates/card.dsn",
                "thing card\n  structure.template: true\n\n  thing header\n    structure.slot: header\n\n    \
                 thing fallback\n\n  thing body\n    structure.slot: default\n\n    thing empty\n",
            ),
            (
                "screens/s.dsn",
                "thing s\n  state.local: { $title = \"Hi\" }\n\n  thing panel\n    structure.instance: card\n\n    \
                 thing save\n      content.text.value: $title\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let body = h.find("screens/s.dsn#s/panel/.body");
    let save = h.find("screens/s.dsn#s/panel/save");
    assert_eq!(h.rt.parent(save), Some(body), "a fill thing's parent is its placeholder");
    assert_eq!(h.leaf(save, "content.text.value"), Value::text("Hi"), "fill things read their host's names");
    assert!(h.rt.find("screens/s.dsn#s/panel/.body/empty").is_none());
    h.find("screens/s.dsn#s/panel/.header/fallback");
    assert!(h.diagnostics().is_empty());
}

#[test]
fn a_two_way_input_value_takes_built_in_writes() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $text = \"a\" }\n\n  thing two\n    input.value: $text\n    input.type: line\n\n  \
             thing one\n    input.value: \"fixed\"\n    input.type: line\n\n  thing free\n    input.type: line\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let [two, one, free] = ["two", "one", "free"].map(|n| h.find(&format!("screens/s.dsn#s/{n}")));
    let host = &mut *h.host;
    assert_eq!(h.rt.bind_source(host, two, leaf!("input.value")), BindSource::TwoWay);
    assert_eq!(h.rt.bind_source(host, one, leaf!("input.value")), BindSource::OneWay);
    assert_eq!(h.rt.bind_source(host, free, leaf!("input.value")), BindSource::Uncontrolled);
    assert_eq!(h.rt.builtin_write(host, two, leaf!("input.value"), Value::text("ab")), Ok(true));
    assert_eq!(h.rt.builtin_write(host, free, leaf!("input.value"), Value::text("typed")), Ok(true));
    assert_eq!(h.state(s, "text"), Value::text("ab"));
    assert_eq!(h.leaf(two, "input.value"), Value::text("ab"));
    assert_eq!(h.leaf(free, "input.value"), Value::text("typed"));
    assert_eq!(h.leaf(one, "input.value"), Value::text("fixed"));
    assert_eq!(h.leaf(free, "interaction.focus.focusable"), Value::symbol("auto"));
    assert_eq!(
        h.rt.effective(&mut *h.host, free, leaf!("interaction.focus.focusable")),
        Value::Boolean(true)
    );
    assert_eq!(h.rt.effective(&mut *h.host, free, leaf!("interaction.cursor")), Value::symbol("i-beam"));
}

/// schema/00 §9.2 item 2: a line whose value is an lvalue is two-way
/// whatever its value, so an optional lvalue that is `none` still takes
/// built-in writes, also after one cleared it.
#[test]
fn a_two_way_bind_to_an_optional_that_is_none_takes_built_in_writes() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $sel: text?, $picked: text? = \"b\" }\n\n  \
             thing list\n    manipulation.selection.mode: single\n    manipulation.selection.value: $sel\n\n  \
             thing other\n    manipulation.selection.mode: single\n    manipulation.selection.value: $picked\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let [list, other] = ["list", "other"].map(|n| h.find(&format!("screens/s.dsn#s/{n}")));
    let host = &mut *h.host;
    let leaf = leaf!("manipulation.selection.value");
    assert_eq!(h.rt.bind_source(host, list, leaf), BindSource::TwoWay);
    assert_eq!(h.rt.builtin_write(host, list, leaf, Value::text("a")), Ok(true));
    assert_eq!(h.state(s, "sel"), Value::text("a"));
    assert_eq!(h.leaf(list, leaf.path()), Value::text("a"));

    let host = &mut *h.host;
    assert_eq!(h.rt.builtin_write(host, other, leaf, Value::None), Ok(true));
    assert_eq!(h.state(s, "picked"), Value::None);
    let host = &mut *h.host;
    assert_eq!(h.rt.bind_source(host, other, leaf), BindSource::TwoWay);
    assert_eq!(h.rt.builtin_write(host, other, leaf, Value::text("c")), Ok(true));
    assert_eq!(h.state(s, "picked"), Value::text("c"));
    assert_eq!(h.leaf(other, leaf.path()), Value::text("c"));
    assert!(h.diagnostics().is_empty());
}

/// schema/00 §9.3 item 5: a bind leaf whose one-way line or spread stops
/// assigning it starts, as the engine's own value, from the last value
/// they gave it by the end of a transaction; built-in writes go on from
/// there, and a line that assigns it again takes over.
#[test]
fn a_released_bind_leaf_starts_from_its_last_value() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: set $text = \"xyz\"\n  \
             interaction.pointer.double-click: set $held = false\n  \
             interaction.pointer.context: [\n    set $late = \"two\",\n    set $both = false,\n  ]\n  \
             interaction.pointer.press: set $held = true\n  \
             state.local: {\n    $held = true,\n    $text = \"abc\",\n    $both = true,\n    \
             $late = \"one\",\n    $spread: any = { input.value: \"s\" },\n  }\n\n  \
             thing field\n    input.value: $held ? $text : none\n\n  \
             thing same\n    input.value: $both ? $late : none\n\n  \
             thing spread\n    interaction.pointer.click: set $spread = {}\n    structure.spread: $spread\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let [field, same, spread] = ["field", "same", "spread"].map(|n| h.find(&format!("screens/s.dsn#s/{n}")));
    for thing in [field, same, spread] {
        h.leaf(thing, "input.value");
    }
    h.click(s);
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.leaf(field, "input.value"), Value::text("xyz"), "released, it keeps the last value");
    let host = &mut *h.host;
    assert_eq!(h.rt.bind_source(host, field, leaf!("input.value")), BindSource::Uncontrolled);
    assert_eq!(h.rt.builtin_write(host, field, leaf!("input.value"), Value::text("xyzw")), Ok(true));
    assert_eq!(h.leaf(field, "input.value"), Value::text("xyzw"), "built-in writes go on from it");
    h.fire(s, "interaction.pointer.press", Payload::none());
    assert_eq!(h.leaf(field, "input.value"), Value::text("xyz"), "controlled again, the line decides");

    h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(h.leaf(same, "input.value"), Value::text("one"), "a value only its last transaction saw");
    h.click(spread);
    assert_eq!(h.leaf(spread, "input.value"), Value::text("s"), "a spread that drops the key");
    assert!(h.diagnostics().is_empty());
}

/// 07 §4.1 item 4, schema/00 §9.3 item 5: a built-in's write to a bind
/// leaf a handler released earlier in the same transaction is final: the
/// check point does not start the leaf from its line's last value over it.
#[test]
fn a_built_in_write_after_a_release_in_its_transaction_is_final() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $held = true }\n\n  \
             thing field\n    input.type: line\n    interaction.pointer.click: set $held = false\n    \
             input.value: $held ? \"abc\" : none\n    \
             input.selection: $held ? { start: 1, end: 1 } : none\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let field = h.find("screens/s.dsn#s/field");
    let range =
        |start: f64, end: f64| record(&[("start", Value::Number(start)), ("end", Value::Number(end))]);
    assert_eq!(h.leaf(field, "input.selection"), range(1.0, 1.0));
    h.time += 16.0;
    let host = &mut *h.host;
    h.rt.begin_task(host, TaskKind::Input { activation: true }, h.time);
    let click = Event::ontology("interaction.pointer.click").unwrap();
    h.rt.dispatch(host, field, &click, &Payload::none());
    assert_eq!(h.rt.bind_source(host, field, leaf!("input.value")), BindSource::Uncontrolled);
    assert_eq!(h.rt.builtin_write(host, field, leaf!("input.value"), Value::text("abcx")), Ok(true));
    assert_eq!(h.rt.builtin_write(host, field, leaf!("input.selection"), range(3.0, 3.0)), Ok(true));
    h.rt.end_task(host);
    assert_eq!(h.leaf(field, "input.value"), Value::text("abcx"), "the built-in's value stays");
    assert_eq!(h.leaf(field, "input.selection"), range(3.0, 3.0));
    assert!(h.diagnostics().is_empty());
}

/// 07 §4.3, schema/00 §9.3 item 5: a value a bind leaf's line gives it
/// only inside a savepoint that rolls back never becomes the engine's own,
/// even when that savepoint is the first to read the leaf.
#[test]
fn a_rolled_back_line_value_does_not_reach_an_uncontrolled_leaf() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: [\n    set $held = true,\n    \
             add @field.input.value to $log,\n    set $log[5] = \"x\",\n  ]\n  \
             state.local: { $held = false, $log: list<text> = [] }\n\n  \
             thing field\n    input.value: $held ? \"abc\" : none\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let field = h.find("screens/s.dsn#s/field");
    let host = &mut *h.host;
    assert_eq!(h.rt.builtin_write(host, field, leaf!("input.value"), Value::text("typed")), Ok(true));
    h.click(s);
    let diagnostics = h.diagnostics();
    assert!(diagnostics.iter().any(|d| d.starts_with("R7002 screens/s.dsn#s")), "{diagnostics:?}");
    assert_eq!(h.state(s, "held"), Value::Boolean(false));
    assert_eq!(h.state(s, "log"), Value::list(Vec::new()));
    assert_eq!(h.leaf(field, "input.value"), Value::text("typed"), "the rolled back value is gone");
}

/// schema/00 §9.3 item 5: the value a bind leaf's line gives it only
/// inside the transaction its thing mounts in never commits, so a leaf
/// that transaction releases starts from the schema default.
#[test]
fn a_leaf_released_in_the_transaction_it_mounts_in_starts_from_the_default() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $held = true }\n\n  \
             thing field\n    lifecycle.mount: set $held = false\n    input.value: $held ? \"abc\" : none\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let field = h.find("screens/s.dsn#s/field");
    assert_eq!(h.state(s, "held"), Value::Boolean(false), "lifecycle.mount released it");
    assert_eq!(h.leaf(field, "input.value"), Value::text(""));
    assert!(h.diagnostics().is_empty());
}

/// schema/00 §9.3 item 5: a bind leaf released in the task its thing
/// mounts in, before anything read it, starts from the value its line gave
/// it when the mount committed.
#[test]
fn a_leaf_released_in_the_task_it_mounts_keeps_its_last_value() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: set $show = true\n  \
             logic.when($show, changes): set $held = false\n  \
             state.local: { $show = false, $held = true }\n\n  \
             thing field\n    existence.mounted: $show\n    input.value: $held ? \"abc\" : none\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    assert_eq!(h.state(s, "held"), Value::Boolean(false), "the watcher released it");
    let field = h.find("screens/s.dsn#s/field");
    let host = &mut *h.host;
    assert_eq!(h.rt.bind_source(host, field, leaf!("input.value")), BindSource::Uncontrolled);
    assert_eq!(h.leaf(field, "input.value"), Value::text("abc"));
    assert!(h.diagnostics().is_empty());
}

/// 07 §4.2 item 2, schema/00 §9.3 item 5: a thing whose unmount rolls
/// back with its transaction (R7206) comes back still following its bind
/// leaves, so a later release keeps the last value.
#[test]
fn a_thing_whose_unmount_rolled_back_still_holds_its_leaves() {
    let grow = vec!["set $t = \"{$t}{$t}\""; 20].join(",\n    ");
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            &format!(
                "thing s\n  interaction.pointer.click: [\n    {grow},\n  ]\n  \
                 interaction.pointer.double-click: set $show = false\n  \
                 interaction.pointer.context: set $held = false\n  \
                 state.local: {{ $t = \"x\", $show = true, $held = true }}\n\n  \
                 thing field\n    existence.mounted: $show\n    input.value: $held ? \"abc\" : none\n\n  \
                 thing hog\n    existence.mounted: not $show\n    \
                 state.local: {{ $m: list<text> = map(range(95), $i -> $t) }}\n"
            ),
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let field = h.find("screens/s.dsn#s/field");
    h.click(s);
    assert!(h.diagnostics().is_empty());
    // Mounting the hog would pass LIVE_CELLS: the maintenance that unmounts
    // the field rolls back, every time it runs.
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    let codes: Vec<String> = h.diagnostics().iter().map(|d| d[..5].to_string()).collect();
    assert!(codes.contains(&"R7206".to_string()), "{codes:?}");
    assert_eq!(h.find("screens/s.dsn#s/field"), field, "the field is back");
    h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(h.leaf(field, "input.value"), Value::text("abc"));
}

/// schema/00 §9.2 item 3: built-in changes to a one-way `edge` leaf hold
/// between its expression's changes and write nothing back. The
/// expression's value applies again, and at once, when it changes; the
/// value it had before does not bring an ended change back, and a change a
/// savepoint rolls back is none. Released, the leaf keeps the value a
/// built-in moved it to (§9.3 item 5).
#[test]
fn a_one_way_edge_leaf_keeps_built_in_changes_between_its_changes() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $n = 1, $s = 0, $on = true, $log: list<number> = [] }\n\n  \
             thing field\n    input.type: line\n    interaction.focus.focused: $n == 0\n    \
             input.selection: $on ? { start: $s, end: $s } : none\n\n  \
             thing bump\n    interaction.pointer.click: set $n = $n + 1\n\n  \
             thing clear\n    interaction.pointer.click: set $n = 0\n\n  \
             thing step\n    interaction.pointer.click: [\n      set $s = $s + 1,\n      \
             add @field.input.selection.start to $log,\n    ]\n\n  \
             thing zero\n    interaction.pointer.click: set $s = 0\n\n  \
             thing fail\n    interaction.pointer.click: [\n      set $s = 5,\n      set $log[9] = 0,\n    ]\n\n  \
             thing off\n    interaction.pointer.click: set $on = false\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let [field, bump, clear, step, zero, fail, off] =
        ["field", "bump", "clear", "step", "zero", "fail", "off"]
            .map(|n| h.find(&format!("screens/s.dsn#s/{n}")));
    let focused = leaf!("interaction.focus.focused");
    let range =
        |start: f64, end: f64| record(&[("start", Value::Number(start)), ("end", Value::Number(end))]);

    assert_eq!(h.leaf(field, "interaction.focus.focused"), Value::Boolean(false));
    let host = &mut *h.host;
    assert_eq!(h.rt.bind_source(host, field, focused), BindSource::OneWay);
    assert_eq!(h.rt.builtin_write(host, field, focused, Value::Boolean(true)), Ok(true));
    assert_eq!(h.leaf(field, "interaction.focus.focused"), Value::Boolean(true), "the focus moved");
    assert_eq!(h.state(s, "n"), Value::Number(1.0), "nothing is written back");
    h.click(bump);
    assert_eq!(h.leaf(field, "interaction.focus.focused"), Value::Boolean(true), "the value stayed false");
    h.click(clear);
    assert_eq!(h.leaf(field, "interaction.focus.focused"), Value::Boolean(true), "it changed to true");
    h.click(bump);
    assert_eq!(h.leaf(field, "interaction.focus.focused"), Value::Boolean(false), "and back to false");

    assert_eq!(h.leaf(field, "input.selection"), range(0.0, 0.0));
    let host = &mut *h.host;
    assert_eq!(h.rt.builtin_write(host, field, leaf!("input.selection"), range(2.0, 3.0)), Ok(true));
    assert_eq!(h.leaf(field, "input.selection"), range(2.0, 3.0), "the caret moved");
    h.click(step);
    assert_eq!(h.state(s, "log"), Value::list(vec![Value::Number(1.0)]), "the change applies at once");
    assert_eq!(h.leaf(field, "input.selection"), range(1.0, 1.0));
    h.click(zero);
    assert_eq!(h.leaf(field, "input.selection"), range(0.0, 0.0), "the old value does not bring it back");
    let host = &mut *h.host;
    assert_eq!(h.rt.builtin_write(host, field, leaf!("input.selection"), range(4.0, 4.0)), Ok(true));
    h.click(fail);
    assert_eq!(h.state(s, "s"), Value::Number(0.0));
    assert_eq!(h.leaf(field, "input.selection"), range(4.0, 4.0), "a rolled back change is none");
    let codes: Vec<String> = h.diagnostics().iter().map(|d| d[..5].to_string()).collect();
    assert_eq!(codes, ["R7002"]);
    h.click(off);
    let host = &mut *h.host;
    assert_eq!(h.rt.bind_source(host, field, leaf!("input.selection")), BindSource::Uncontrolled);
    assert_eq!(h.leaf(field, "input.selection"), range(4.0, 4.0), "released, it keeps the moved value");
    assert!(h.diagnostics().is_empty());
}

/// schema/00 §9.2: a built-in change to a one-way `edge` leaf ends when a
/// two-way line takes the leaf over, even one whose value is the one the
/// change was made against; the one-way line that takes it back applies
/// its own value.
#[test]
fn a_two_way_line_taking_over_ends_a_built_in_change() {
    let package = package(
        "s",
        &[
            (
                "templates/toggle.dsn",
                "thing toggle\n  structure.template: true\n  state.local: { $f = false }\n  \
                 interaction.focus.focused: $f\n",
            ),
            (
                "screens/s.dsn",
                "thing s\n  interaction.pointer.click: [\n    set $use = false,\n    \
                 add @field.interaction.focus.focused to $log,\n  ]\n  \
                 interaction.pointer.double-click: set $use = true\n  \
                 state.local: { $use = true, $log: list<boolean> = [] }\n\n  \
                 thing field\n    structure.instance: toggle\n    \
                 interaction.focus.focused: $use ? false : none\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let field = h.find("screens/s.dsn#s/field");
    let focused = leaf!("interaction.focus.focused");
    let host = &mut *h.host;
    assert_eq!(h.rt.bind_source(host, field, focused), BindSource::OneWay);
    assert_eq!(h.rt.builtin_write(host, field, focused, Value::Boolean(true)), Ok(true));
    assert_eq!(h.leaf(field, "interaction.focus.focused"), Value::Boolean(true));
    h.click(s);
    assert_eq!(h.state(s, "log"), Value::list(vec![Value::Boolean(false)]), "at once");
    let host = &mut *h.host;
    assert_eq!(h.rt.bind_source(host, field, focused), BindSource::TwoWay);
    assert_eq!(h.leaf(field, "interaction.focus.focused"), Value::Boolean(false), "the two-way line decides");
    let host = &mut *h.host;
    assert_eq!(h.rt.builtin_write(host, field, focused, Value::Boolean(true)), Ok(true));
    assert_eq!(h.state(field, "f"), Value::Boolean(true), "written back");
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.leaf(field, "interaction.focus.focused"), Value::Boolean(false), "the one-way line again");
    assert!(h.diagnostics().is_empty());
}

#[test]
fn effective_leaves_inherit() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.cursor: pointer\n\n  thing a\n    existence.visible: false\n    \
             layout.direction: rtl\n\n    thing b\n      existence.visible: true\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let b = h.find("screens/s.dsn#s/a/b");
    let host = &mut *h.host;
    assert_eq!(h.rt.effective(host, b, leaf!("existence.visible")), Value::Boolean(false));
    assert_eq!(h.rt.leaf(host, b, leaf!("existence.visible")), Value::Boolean(true));
    assert_eq!(h.rt.effective(host, b, leaf!("layout.direction")), Value::symbol("rtl"));
    assert_eq!(
        h.rt.effective(host, s, leaf!("layout.direction")),
        Value::symbol("ltr"),
        "from the environment"
    );
    assert_eq!(h.rt.effective(host, b, leaf!("interaction.cursor")), Value::symbol("pointer"));
    assert_eq!(h.rt.effective(host, b, leaf!("existence.enabled")), Value::Boolean(true));
}

#[test]
fn disabled_things_skip_input_keys_but_run_lifecycle() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: add \"s\" to $log\n  state.local: { $log: list<text> = [] }\n\n  \
             thing off\n    existence.enabled: false\n    interaction.pointer.click: add \"off\" to $log\n    \
             lifecycle.mount: add \"mounted\" to $log\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let off = h.find("screens/s.dsn#s/off");
    h.click(off);
    assert_eq!(h.state(s, "log"), texts(&["mounted", "s"]), "the event bubbles past the disabled thing");
}

#[test]
fn stop_ends_bubbling_and_capture_runs_first() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: add \"bubble s\" to $log\n  \
             events.capture.interaction.pointer.click: add \"capture s\" to $log\n  \
             state.local: { $log: list<text> = [] }\n\n  thing a\n    interaction.pointer.click: [\n      \
             add \"bubble a\" to $log,\n      stop,\n    ]\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let a = h.find("screens/s.dsn#s/a");
    let (outcome, _) = h.click(a);
    assert!(outcome.stopped && outcome.consumed && !outcome.prevented);
    assert_eq!(h.state(s, "log"), texts(&["capture s", "bubble a"]));
}

#[test]
fn a_handler_in_an_ancestor_resolves_a_descendant_instances_event() {
    let package = package(
        "s",
        &[
            (
                "templates/button.dsn",
                "thing button\n  interaction.pointer.click: emit press { label: $label }\n  \
                 events.custom: [press: { label: text }]\n  structure.template: true\n  \
                 structure.parameters: { $label: text }\n  structure.example: { label: \"x\" }\n",
            ),
            (
                "screens/s.dsn",
                "thing s\n  events.on.press: add event.label to $log\n  state.local: { $log: list<text> = [] }\n\n  \
                 thing group\n    thing ok\n      label: \"OK\"\n      structure.instance: button\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let ok = h.find("screens/s.dsn#s/group/ok");
    h.click(ok);
    assert_eq!(h.state(s, "log"), texts(&["OK"]));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn a_key_rename_keeps_the_copy_and_its_state() {
    let package = package(
        "s",
        &[
            ("types.dsn", "type Todo key id\n  id: text\n  title: text\n"),
            (
                "screens/s.dsn",
                "thing s\n  interaction.pointer.double-click: set $items[id: \"a\"].id = \"z\"\n  \
                 state.local: { $items: list<Todo> = [{ id: \"a\", title: \"A\" }, { id: \"b\", title: \"B\" }] }\n\n  \
                 thing row\n    interaction.pointer.click: increment $n\n    state.local: { $n = 0 }\n    \
                 structure.each: $items as $todo\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let a = h.find("screens/s.dsn#s/row[\"a\"]");
    h.click(a);
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert!(h.rt.is_mounted(a), "the renamed copy stays");
    assert_eq!(h.state(a, "n"), Value::Number(1.0));
    assert_eq!(&*h.rt.info(a).unwrap().identity, "screens/s.dsn#s/row[\"z\"]");
    assert!(h.diagnostics().is_empty());
}

/// 07 §9 item 5: a rename moves a copy once. When a watcher's write makes
/// the same task reconcile the list again, the copy that took the renamed
/// key keeps it and the copy mounted for the old key keeps that one.
#[test]
fn a_rename_applies_once_per_task() {
    let package = package(
        "s",
        &[
            ("types.dsn", "type Todo key id\n  id: text\n  title: text\n"),
            (
                "screens/s.dsn",
                "thing s\n  interaction.pointer.click: [\n    set $items[id: \"a\"].id = \"z\",\n    \
                 add { id: \"a\", title: \"\" } to $items,\n  ]\n  \
                 logic.when(count($items), changes): set $items[id: \"b\"].title = \"seen\"\n  \
                 state.local: {\n    \
                 $items: list<Todo> = [{ id: \"a\", title: \"\" }, { id: \"b\", title: \"\" }],\n    \
                 $log: list<text> = [],\n  }\n\n  \
                 thing row\n    interaction.pointer.context: increment $n\n    \
                 lifecycle.mount: add \"mount {$todo.id}\" to $log\n    \
                 lifecycle.destroy: add \"destroy {$todo.id}\" to $log\n    \
                 state.local: { $n = 0 }\n    structure.each: $items as $todo\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let a = h.find("screens/s.dsn#s/row[\"a\"]");
    h.fire(a, "interaction.pointer.context", Payload::none());
    h.click(s);
    let Value::List(items) = h.state(s, "items") else { panic!() };
    assert_eq!(
        items[1],
        record(&[("id", Value::text("b")), ("title", Value::text("seen"))]),
        "the watcher ran"
    );
    let rows = h.rt.children(s);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0], a);
    assert_eq!(&*h.rt.info(a).unwrap().identity, "screens/s.dsn#s/row[\"z\"]");
    assert_eq!(h.state(a, "n"), Value::Number(1.0));
    assert_eq!(&*h.rt.info(rows[2]).unwrap().identity, "screens/s.dsn#s/row[\"a\"]");
    assert_eq!(h.state(s, "log"), texts(&["mount a", "mount b", "mount a"]));
    assert!(h.diagnostics().is_empty());
}

/// 07 §9 item 5: a rename onto the key of an item removed in the same task
/// gives that key, with its state, to the renamed copy; the removed item's
/// copy unmounts. Through a chain of renames, only the copy the renames
/// moved follows them.
#[test]
fn a_rename_onto_a_removed_key_takes_the_key() {
    let package = package(
        "s",
        &[
            ("types.dsn", "type Todo key id\n  id: text\n"),
            (
                "screens/s.dsn",
                "thing s\n  interaction.pointer.click: [\n    remove $items[1] from $items,\n    \
                 set $items[id: \"a\"].id = \"b\",\n  ]\n  \
                 interaction.pointer.double-click: [\n    remove $items[2] from $items,\n    \
                 set $items[id: \"c\"].id = \"d\",\n    set $items[id: \"d\"].id = \"e\",\n  ]\n  \
                 state.local: {\n    \
                 $items: list<Todo> = [{ id: \"a\" }, { id: \"b\" }, { id: \"c\" }, { id: \"d\" }],\n    \
                 $log: list<text> = [],\n  }\n\n  \
                 thing row\n    interaction.pointer.context: increment $n\n    \
                 lifecycle.destroy: add \"destroy {$todo.id} {$n}\" to $log\n    \
                 state.local: { $n = 0 }\n    structure.each: $items as $todo\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let row = |h: &Harness, key: &str| h.find(&format!("screens/s.dsn#s/row[\"{key}\"]"));
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|key| row(&h, key));
    for (thing, count) in [(a, 1), (b, 2), (c, 3), (d, 4)] {
        for _ in 0..count {
            h.fire(thing, "interaction.pointer.context", Payload::none());
        }
    }
    h.click(s);
    assert_eq!(h.rt.children(s), vec![a, c, d]);
    assert!(!h.rt.is_mounted(b), "the removed item's copy unmounts");
    assert_eq!(h.state(a, "n"), Value::Number(1.0), "the renamed copy keeps its state");
    assert_eq!(&*h.rt.info(a).unwrap().identity, "screens/s.dsn#s/row[\"b\"]");
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.rt.children(s), vec![a, c]);
    assert!(!h.rt.is_mounted(d));
    assert_eq!(h.state(c, "n"), Value::Number(3.0));
    assert_eq!(&*h.rt.info(c).unwrap().identity, "screens/s.dsn#s/row[\"e\"]");
    assert_eq!(h.state(s, "log"), texts(&["destroy b 2", "destroy d 4"]));
    assert!(h.diagnostics().is_empty());
}

/// 07 §9 item 5: an item added in the same task has no copy to rename, so
/// renamed onto the key of a removed item it gets a new copy, and the
/// removed item's copy still unmounts with its state.
#[test]
fn a_new_item_renamed_onto_a_removed_key_gets_a_new_copy() {
    let package = package(
        "s",
        &[
            ("types.dsn", "type Todo key id\n  id: text\n"),
            (
                "screens/s.dsn",
                "thing s\n  interaction.pointer.click: [\n    remove $items[0] from $items,\n    \
                 add { id: \"n\" } to $items,\n    set $items[id: \"n\"].id = \"a\",\n  ]\n  \
                 state.local: { $items: list<Todo> = [{ id: \"a\" }, { id: \"b\" }], $log: list<text> = [] }\n\n  \
                 thing row\n    interaction.pointer.context: increment $n\n    \
                 lifecycle.mount: add \"mount {$todo.id}\" to $log\n    \
                 lifecycle.destroy: add \"destroy {$todo.id} {$n}\" to $log\n    \
                 state.local: { $n = 0 }\n    structure.each: $items as $todo\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let [a, b] = ["a", "b"].map(|key| h.find(&format!("screens/s.dsn#s/row[\"{key}\"]")));
    h.fire(a, "interaction.pointer.context", Payload::none());
    h.click(s);
    assert!(!h.rt.is_mounted(a), "the removed item's copy unmounts");
    let rows = h.rt.children(s);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], b);
    assert_eq!(&*h.rt.info(rows[1]).unwrap().identity, "screens/s.dsn#s/row[\"a\"]");
    assert_eq!(h.state(rows[1], "n"), Value::Number(0.0), "a new copy");
    assert_eq!(h.state(s, "log"), texts(&["mount a", "mount b", "destroy a 1", "mount a"]));
    assert!(h.diagnostics().is_empty());
}

/// 03 §8.3 item 1, 07 §9 item 3: a keyed named element type keys its copies
/// by its key field whatever expression gives the source, so editing
/// another field keeps each copy and its state. With an `any` source, a
/// record of a keyed type is keyed by that type's field; a record of none
/// is reported rather than keyed silently by the whole record.
#[test]
fn default_keys_follow_the_element_type() {
    let row = "    interaction.pointer.click: increment $n\n    state.local: { $n = 0 }\n";
    let package = package(
        "s",
        &[
            ("types.dsn", "type Todo key id\n  id: text\n  title: text\n"),
            (
                "screens/s.dsn",
                &format!(
                    "thing s\n  interaction.pointer.click: [\n    set $items[id: \"a\"].title = \"Z\",\n    \
                     set $loose = [{{ id: \"a\", title: \"Z\" }}],\n  ]\n  \
                     state.local: {{\n    $items: list<Todo> = [{{ id: \"a\", title: \"A\" }}],\n    \
                     $loose: any = [{{ id: \"a\", title: \"A\" }}],\n    $bare: any = [{{ x: 1 }}],\n  }}\n\n  \
                     thing joined\n{row}    structure.each: concat($items, [])\n\n  \
                     thing chosen\n{row}    structure.each: $items ?? []\n\n  \
                     thing loose\n{row}    structure.each: $loose\n\n  \
                     thing bare\n    structure.each: $bare\n"
                ),
            ),
        ],
    );
    let errors: Vec<_> = crate::check::check_package(&package).into_iter().filter(|d| d.is_error()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut h = Harness::launch(&package);
    let copies = ["joined", "chosen", "loose"].map(|n| h.find(&format!("screens/s.dsn#s/{n}[\"a\"]")));
    for copy in copies {
        h.click(copy);
    }
    for copy in copies {
        assert!(h.rt.is_mounted(copy), "editing the title keeps the copy");
        assert_eq!(h.state(copy, "n"), Value::Number(1.0));
    }
    h.find("screens/s.dsn#s/bare[{ x%3A 1 }]");
    assert!(h.diagnostics().iter().any(|d| d.starts_with("D3302 screens/s.dsn#s/bare")));
}

/// 05 §8.4 item 2, §12 item 2: a test position whose static type is `any`
/// casts its value to boolean, and a failed cast is R7006; only an optional
/// of another type is a presence test.
#[test]
fn an_any_test_is_cast_to_boolean() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: if $five then set $ran = true\n  \
             logic.when($five): set $fired = true\n  logic.when($yes): set $also = true\n  \
             state.local: {\n    $five: any = 5,\n    $yes: any = true,\n    $empty: any,\n    \
             $name: text? = \"x\",\n    $ran = false,\n    $fired = false,\n    $also = false,\n  }\n\n  \
             thing cond\n    content.text.value: $five ? \"y\" : \"n\"\n\n  \
             thing guard\n    content.text.value: match { $five: \"y\", _: \"n\" }\n\n  \
             thing none\n    content.text.value: $empty ? \"y\" : \"n\"\n\n  \
             thing boolean\n    content.text.value: $yes ? \"y\" : \"n\"\n\n  \
             thing presence\n    content.text.value: $name ? \"y\" : \"n\"\n\n  \
             thing derived\n    content.text.value: $d\n    state.derived: { $d = $five ? \"y\" : \"n\" }\n\n  \
             thing lambda\n    content.text.value: first(map([1], $x -> $five ? \"y\" : \"n\"))\n\n  \
             thing looped\n    interaction.pointer.click: each [1] as $x do if $five then set $ran = true\n",
        )],
    );
    let errors: Vec<_> = crate::check::check_package(&package).into_iter().filter(|d| d.is_error()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let text = |h: &mut Harness, name: &str| {
        let thing = h.find(&format!("screens/s.dsn#s/{name}"));
        h.leaf(thing, "content.text.value")
    };
    assert_eq!(text(&mut h, "cond"), Value::text(""), "the leaf falls back to its default");
    assert_eq!(text(&mut h, "guard"), Value::text(""));
    assert_eq!(text(&mut h, "none"), Value::text(""));
    assert_eq!(text(&mut h, "boolean"), Value::text("y"));
    assert_eq!(text(&mut h, "presence"), Value::text("y"));
    assert_eq!(text(&mut h, "derived"), Value::text(""));
    assert_eq!(text(&mut h, "lambda"), Value::text(""));
    assert_eq!(h.state(s, "fired"), Value::Boolean(false));
    assert_eq!(h.state(s, "also"), Value::Boolean(true));
    let failed = |h: &mut Harness| -> Vec<String> {
        h.diagnostics()
            .into_iter()
            .filter_map(|d| {
                d.strip_prefix("R7006 screens/s.dsn#").map(|d| d.split(':').next().unwrap_or("").to_string())
            })
            .collect()
    };
    assert_eq!(
        failed(&mut h),
        ["s", "s/cond", "s/guard", "s/none", "s/derived", "s/lambda"],
        "the watcher's test and the leaves"
    );
    h.click(s);
    assert_eq!(h.state(s, "ran"), Value::Boolean(false));
    assert_eq!(failed(&mut h), ["s"], "the `if` test");
    let looped = h.find("screens/s.dsn#s/looped");
    h.click(looped);
    assert_eq!(h.state(s, "ran"), Value::Boolean(false));
    assert_eq!(failed(&mut h), ["s/looped", "s"], "an `if` test in an `each` body");
}

/// A `logic.when` key runs the checker's parse of its condition, so the
/// static facts about the nodes inside it hold: here a test of type `any`
/// (05 §8.4 item 2) that is not the whole condition.
#[test]
fn a_when_condition_keeps_its_static_facts() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  logic.when(($five ? 1 : 2) == 1): set $fired = true\n  \
             logic.when(($yes ? 1 : 2) == 1): set $also = true\n  \
             state.local: { $five: any = 5, $yes: any = true, $fired = false, $also = false }\n",
        )],
    );
    let errors: Vec<_> = crate::check::check_package(&package).into_iter().filter(|d| d.is_error()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.state(s, "fired"), Value::Boolean(false), "5 is not a boolean");
    assert_eq!(h.state(s, "also"), Value::Boolean(true));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7006 screens/s.dsn#s:")));
}

/// 05 §12 item 3: `a ?? b` with `a: any` and `b` of another type has the
/// type of `b`, so a present `a` is cast to it, and a failed cast is R7006.
#[test]
fn an_any_coalesce_casts_to_the_right_side() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $text: any = \"x\", $five: any = 5, $point: any = { x: 1, y: 2, z: 3 } }\n\n  \
             thing number\n    content.text.value: \"{$five ?? 0}\"\n\n  \
             thing failed\n    content.text.value: \"{$text ?? 0}\"\n\n  \
             thing projected\n    content.text.value: format-json($point ?? { x: 0, y: 0 })\n\n  \
             thing kept\n    content.text.value: \"{$text ?? $five}\"\n",
        )],
    );
    let errors: Vec<_> = crate::check::check_package(&package).into_iter().filter(|d| d.is_error()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut h = Harness::launch(&package);
    let text = |h: &mut Harness, name: &str| {
        let thing = h.find(&format!("screens/s.dsn#s/{name}"));
        h.leaf(thing, "content.text.value")
    };
    assert_eq!(text(&mut h, "number"), Value::text("5"));
    assert_eq!(text(&mut h, "failed"), Value::text(""), "the leaf falls back to its default");
    assert_eq!(text(&mut h, "projected"), Value::text("{\"x\":1,\"y\":2}"), "the record is projected");
    assert_eq!(text(&mut h, "kept"), Value::text("x"), "an `any` right side casts nothing");
    let failed: Vec<String> = h.diagnostics().into_iter().filter(|d| d.starts_with("R7006")).collect();
    assert_eq!(failed.len(), 1, "{failed:#?}");
    assert!(failed.iter().all(|d| d.starts_with("R7006 screens/s.dsn#s/failed")), "{failed:#?}");
}

/// 05 §14.2 item 3: the choice of an overload is static, so a call runs
/// the form the checker chose. An `any` argument must fit that form
/// (R7006), and `inside`'s Rect form, listed first, tests a rectangle whole
/// (§15.2).
#[test]
fn a_call_runs_the_overload_the_checker_chose() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: {\n    $map: any = { a: 1, b: 2 },\n    $text: any = \"abc\",\n    \
             $point: any = { x: 1, y: 1 },\n    $counts: map<number> = { a: 1 },\n    $b: text = \"b\",\n  }\n\n  \
             thing rect\n    content.text.value: inside(rect(1, 1, 20, 20), rect(0, 0, 10, 10)) ? \"y\" : \"n\"\n\n  \
             thing point\n    content.text.value: inside(point(1, 1), rect(0, 0, 10, 10)) ? \"y\" : \"n\"\n\n  \
             thing literal\n    content.text.value: inside({ x: 1, y: 1 }, rect(0, 0, 10, 10)) ? \"y\" : \"n\"\n\n  \
             thing typed\n    content.text.value: \"{count($counts)}\"\n\n  \
             thing counted\n    content.text.value: \"{count($map)}\"\n\n  \
             thing indexed\n    content.text.value: \"{index-of($text, $b) ?? -1}\"\n\n  \
             thing sliced\n    content.text.value: \"{count(slice($text, 1))}\"\n\n  \
             thing cornered\n    content.text.value: inside($point, rect(0, 0, 10, 10)) ? \"y\" : \"n\"\n",
        )],
    );
    let errors: Vec<_> = crate::check::check_package(&package).into_iter().filter(|d| d.is_error()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut h = Harness::launch(&package);
    let text = |h: &mut Harness, name: &str| {
        let thing = h.find(&format!("screens/s.dsn#s/{name}"));
        h.leaf(thing, "content.text.value")
    };
    assert_eq!(text(&mut h, "rect"), Value::text("n"), "the whole rectangle is not inside");
    assert_eq!(text(&mut h, "point"), Value::text("y"));
    assert_eq!(text(&mut h, "literal"), Value::text("y"));
    assert_eq!(text(&mut h, "typed"), Value::text("1"));
    for name in ["counted", "indexed", "sliced", "cornered"] {
        assert_eq!(text(&mut h, name), Value::text(""), "{name}: the leaf falls back to its default");
    }
    let mut failed: Vec<String> = h
        .diagnostics()
        .into_iter()
        .filter_map(|d| {
            d.strip_prefix("R7006 screens/s.dsn#s/").map(|d| d.split(':').next().unwrap_or("").to_string())
        })
        .collect();
    failed.sort();
    assert_eq!(failed, ["cornered", "counted", "indexed", "sliced"]);
}

/// 05 §15.4: `sum` of an empty list is the zero value of the call's `N`,
/// and 0 for `list<never>`.
#[test]
fn an_empty_sum_is_the_zero_of_its_kind() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: {\n    $spans: list<duration> = [],\n    $turns: list<angle> = [],\n    \
             $items: list<{ d: duration }> = [],\n    $numbers: list<number> = [],\n    \
             $durations: any = sum($spans),\n    $angles: any = sum($turns),\n    \
             $mapped: any = sum($items, $i -> $i.d),\n    $plain: any = sum($numbers),\n    \
             $never: any = sum([]),\n  }\n",
        )],
    );
    let errors: Vec<_> = crate::check::check_package(&package).into_iter().filter(|d| d.is_error()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.state(s, "durations"), Value::Duration(0.0));
    assert_eq!(h.state(s, "angles"), Value::Angle(0.0));
    assert_eq!(h.state(s, "mapped"), Value::Duration(0.0));
    assert_eq!(h.state(s, "plain"), Value::Number(0.0));
    assert_eq!(h.state(s, "never"), Value::Number(0.0));
}

/// 05 §15.8: `put`, `merge` and `delete-at` walk the static type of their
/// value. A record's steps name its fields and its fields stay, a map's
/// steps create keys, and the result is cast back to the value's type.
#[test]
fn data_paths_follow_the_value_type() {
    let lines = [
        ("added", "put($record, [\"c\"], 2)"),
        ("retyped", "put($record, [\"a\"], \"y\")"),
        ("set", "put($record, [\"a\"], 2)"),
        ("keyed", "put($map, [\"c\"], 2)"),
        ("loose", "put($loose, [\"c\"], 2)"),
        ("merged", "merge($record, [], $extra)"),
        ("mapped", "merge($map, [], $extra)"),
        ("cleared", "delete-at($record, [\"b\"])"),
        ("kept", "delete-at($record, [\"a\"])"),
    ];
    let mut screen = String::from(
        "thing s\n  state.local: {\n    $record: { a: number, b: text? } = { a: 1, b: \"x\" },\n    \
         $map: map<number> = { a: 1 },\n    $loose: any = { a: 1 },\n    $extra: map<number> = { c: 1 },\n  }\n",
    );
    for (name, call) in lines {
        screen.push_str(&format!("\n  thing {name}\n    content.text.value: format-json({call})\n"));
    }
    let package = package("s", &[("screens/s.dsn", &screen)]);
    let errors: Vec<_> = crate::check::check_package(&package).into_iter().filter(|d| d.is_error()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut h = Harness::launch(&package);
    let mut text = |name: &str| {
        let thing = h.find(&format!("screens/s.dsn#s/{name}"));
        h.leaf(thing, "content.text.value")
    };
    assert_eq!(text("added"), Value::text(""), "a record names no field `c`");
    assert_eq!(text("retyped"), Value::text(""), "`a` is a number");
    assert_eq!(text("set"), Value::text("{\"a\":2,\"b\":\"x\"}"));
    assert_eq!(text("keyed"), Value::text("{\"a\":1,\"c\":2}"));
    assert_eq!(text("loose"), Value::text("{\"a\":1,\"c\":2}"));
    assert_eq!(text("merged"), Value::text(""), "a record has no field `c` to merge");
    assert_eq!(text("mapped"), Value::text("{\"a\":1,\"c\":1}"));
    assert_eq!(text("cleared"), Value::text("{\"a\":1,\"b\":null}"));
    assert_eq!(text("kept"), Value::text(""), "`a` is required");
    let mut failed: Vec<String> = h
        .diagnostics()
        .into_iter()
        .filter_map(|d| {
            let (code, rest) = d.split_once(" screens/s.dsn#s/")?;
            Some(format!("{code} {}", rest.split(':').next().unwrap_or("")))
        })
        .collect();
    failed.sort();
    assert_eq!(failed, ["R7002 added", "R7006 kept", "R7006 merged", "R7006 retyped"]);
}

/// schema/00 §13.1–§13.2: a bound carries its unit and an `every` range
/// holds for each item or field, so duration, angle, list and record leaves
/// out of their ranges are clamped, or take their default for `> a`.
#[test]
fn ranges_with_units_and_every_apply_at_runtime() {
    for entry in crate::schema::entries() {
        if let Some(range) = entry.range {
            assert!(props::Range::parse(range).is_some(), "{}: {range}", entry.path);
        }
    }
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: {\n    $d: duration = -5ms,\n    $zero: angle = 0deg,\n    \
             $step: angle = 15deg,\n    $dash: list<number> = [-1, 2],\n    \
             $crop = { x: -0.5, y: 0.5, width: 2, height: 1 },\n  }\n\n  \
             thing a\n    motion.transition.duration: $d\n    manipulation.rotatable.step: $zero\n    \
             content.vector.stroke.dash: $dash\n    content.image.crop: $crop\n\n  \
             thing b\n    manipulation.rotatable.step: $step\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let a = h.find("screens/s.dsn#s/a");
    let b = h.find("screens/s.dsn#s/b");
    assert_eq!(h.leaf(a, "motion.transition.duration"), Value::Duration(0.0), "`≥ 0ms` clamps");
    assert_eq!(h.leaf(a, "manipulation.rotatable.step"), Value::None, "`> 0deg` gives the default");
    assert_eq!(h.leaf(b, "manipulation.rotatable.step"), Value::Angle(15.0));
    assert_eq!(
        h.leaf(a, "content.vector.stroke.dash"),
        Value::list(vec![Value::Number(0.0), Value::Number(2.0)]),
        "`every item ≥ 0`"
    );
    assert_eq!(
        h.leaf(a, "content.image.crop"),
        record(&[
            ("x", Value::Number(0.0)),
            ("y", Value::Number(0.5)),
            ("width", Value::Number(1.0)),
            ("height", Value::Number(1.0)),
        ]),
        "`every field 0..1`"
    );
    assert!(h.diagnostics().is_empty());
}

/// 04 §1.2, 05 §3.8 item 3: a parameter's `range` holds at the argument
/// boundary, so an argument computed out of it is clamped there like a
/// row's value (schema/00 §13.1), and one in it is kept.
#[test]
fn a_parameter_range_clamps_its_argument_at_runtime() {
    let package = package(
        "s",
        &[
            (
                "screens/s.dsn",
                "thing s\n  state.local: { $wide = 80, $low = -3, $mid = 12 }\n\n  \
                 thing a\n    structure.instance: card\n    gap: $wide\n\n  \
                 thing b\n    structure.instance: card\n    gap: $low\n\n  \
                 thing c\n    structure.instance: card\n    gap: $mid\n",
            ),
            (
                "templates/card.dsn",
                "thing card\n  structure.template: true\n  \
                 structure.parameters: { $gap: length range \"0..64\" = 8 }\n  \
                 layout.distribution.gap: $gap\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    for (name, gap) in [("a", 64.0), ("b", 0.0), ("c", 12.0)] {
        let thing = h.find(&format!("screens/s.dsn#s/{name}"));
        assert_eq!(h.leaf(thing, "layout.distribution.gap"), Value::Number(gap), "{name}");
    }
    assert!(h.diagnostics().is_empty());
}

/// 06 §2.4: `increment` moves a time by its duration `by`, floored to whole
/// ms; a result outside the time range is R7004 and rolls the value back.
#[test]
fn increment_moves_a_time_by_a_duration() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: increment $t by 2.5s\n  \
             interaction.pointer.double-click: increment $t by 8640000000000000ms\n  \
             state.local: { $t: time = now() }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.state(s, "t"), Value::Time(1_000.0));
    h.click(s);
    assert_eq!(h.state(s, "t"), Value::Time(3_500.0));
    assert!(h.diagnostics().is_empty());
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(s, "t"), Value::Time(3_500.0));
    assert_eq!(codes(&mut h), ["R7004"]);
}

#[test]
fn a_package_with_an_action_this_build_does_not_run_does_not_start() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: [\n    set $n = 1,\n    scroll self to start,\n  ]\n  \
             state.local: { $n = 0 }\n",
        )],
    );
    let Err(CompileError::Unimplemented(uses)) = Runtime::new(&package) else {
        panic!("the runtime started a package that uses `scroll`")
    };
    let found: Vec<(&str, &str)> = uses.iter().map(|d| (d.code, d.message.as_str())).collect();
    assert_eq!(found, [("R7403", "The action `scroll` is not implemented by this engine build.")]);
}

#[test]
fn check_value_is_the_checkers_own() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.derived: { $checked = check-value(\"geometry.size.width\", \"wide\") }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let checked = h.state(s, "checked");
    assert!(h.diagnostics().is_empty());
    // The checker's `desen::Diagnostic` records, with their codes.
    let Value::Record(checked) = checked else { panic!("{checked:?}") };
    let Some(Value::List(diagnostics)) = checked.get("diagnostics") else { panic!("{checked:?}") };
    let codes: Vec<&Value> = diagnostics
        .iter()
        .filter_map(|d| match d {
            Value::Record(d) => d.get("code"),
            _ => None,
        })
        .collect();
    assert_eq!(codes, [&Value::text("D2406")], "{checked:?}");
}

#[test]
fn environment_tasks_update_environment_readouts() {
    let package = package(
        "s",
        &[("screens/s.dsn", "thing s\n  geometry.size.width: self.responsive.viewport.width / 2\n")],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.leaf(s, "geometry.size.width"), Value::Number(640.0));
    let mut env = globals::default_environment();
    env.viewport.width = 1000.0;
    let update = EnvironmentUpdate { viewport: Some(env.viewport), ..Default::default() };
    h.rt.environment_task(&mut *h.host, 2_000.0, &update);
    assert_eq!(h.leaf(s, "geometry.size.width"), Value::Number(500.0));
}

#[test]
fn show_and_hide_override_visibility_until_remount() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: hide @panel\n  interaction.pointer.double-click: show @panel\n  \
             interaction.pointer.context: hide @live\n  state.local: { $on = true }\n\n  thing panel\n    \
             existence.visible: true\n\n    thing inside\n\n  thing live\n    existence.visible: $on\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let inside = h.find("screens/s.dsn#s/panel/inside");
    h.click(s);
    assert_eq!(h.rt.effective(&mut *h.host, inside, leaf!("existence.visible")), Value::Boolean(false));
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.rt.effective(&mut *h.host, inside, leaf!("existence.visible")), Value::Boolean(true));
    h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(codes(&mut h), ["R7106"]);
}

/// 03 §9, schema/00 §7: runtime spread maps expand groups, prefer smaller
/// coverage, let a later equal key win (R7016) and skip what does not
/// apply (R7015); a composite line assigns its fields' leaves.
#[test]
fn spread_maps_and_composites_assign_leaves() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $map: map<any> = {}, $border: { width: length?, color: color? } = { width: 3 } }\n\n  \
             thing a\n    structure.spread: $map\n\n  thing b\n    appearance.border: $border\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let a = h.find("screens/s.dsn#s/a");
    let b = h.find("screens/s.dsn#s/b");
    assert_eq!(h.leaf(b, "appearance.border.width.top"), Value::Number(3.0));
    assert_eq!(h.leaf(b, "appearance.border.width.start"), Value::Number(3.0));
    let entries: Record = [
        (Rc::from("layout.distribution.padding"), Value::Number(8.0)),
        (Rc::from("layout.distribution.padding.top"), Value::Number(2.0)),
        (Rc::from("layout.distribution.padding.horizontal"), Value::Number(5.0)),
        (Rc::from("geometry.size"), Value::Number(10.0)),
        (Rc::from("geometry.size.width"), Value::Number(20.0)),
        (Rc::from("structure.template"), Value::Boolean(true)),
        (Rc::from("content.text.value"), Value::Number(1.0)),
        (Rc::from("appearance.border.radius.top"), Value::Number(4.0)),
        (Rc::from("appearance.border.radius.start"), Value::Number(6.0)),
    ]
    .into_iter()
    .collect();
    // The map arrives at runtime: written straight into its cell.
    let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
    let mut scope = scope::Scope {
        cx: &mut cx,
        g: &mut h.rt.g,
        site: world::Site::Thing(s, LayerKind::Own),
        event: None,
        tokens: Default::default(),
    };
    let cell = scope.find_var("map").unwrap();
    h.rt.g.write(cell, Value::record(entries));
    assert_eq!(
        h.leaf(a, "layout.distribution.padding.top"),
        Value::Number(2.0),
        "a leaf key beats its group"
    );
    assert_eq!(
        h.leaf(a, "layout.distribution.padding.start"),
        Value::Number(5.0),
        "an alias beats the group"
    );
    assert_eq!(h.leaf(a, "layout.distribution.padding.bottom"), Value::Number(8.0));
    assert_eq!(h.leaf(a, "geometry.size.width"), Value::Number(20.0));
    assert_eq!(h.leaf(a, "geometry.size.height"), Value::Number(10.0));
    assert_eq!(
        h.leaf(a, "structure.template"),
        Value::Boolean(false),
        "static leaves never come from a spread"
    );
    assert_eq!(h.leaf(a, "content.text.value"), Value::text(""), "a value that does not fit is skipped");
    assert_eq!(
        h.leaf(a, "appearance.border.radius.top-start"),
        Value::Number(6.0),
        "the later equal key wins"
    );
    let mut codes = codes(&mut h);
    codes.sort();
    codes.dedup();
    assert_eq!(codes, ["R7015", "R7016"]);
}

#[test]
fn suspension_runs_lifecycle_suspend_with_its_phase() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  lifecycle.suspend: add \"start\" to $log\n  lifecycle.suspend(end): add \"end\" to $log\n  \
             state.local: { $log: list<text> = [] }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let update = EnvironmentUpdate { suspended: Some(true), ..Default::default() };
    h.rt.environment_task(&mut *h.host, 2_000.0, &update);
    let update = EnvironmentUpdate { suspended: Some(false), ..Default::default() };
    h.rt.environment_task(&mut *h.host, 3_000.0, &update);
    assert_eq!(h.state(s, "log"), texts(&["start", "end"]));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn listeners_run_after_the_listened_things_own_keys() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $log: list<text> = [] }\n\n  thing list\n    \
             interaction.pointer.click: add \"list\" to $log\n\n    thing item\n\n  thing watcher\n    \
             events.listen.list.interaction.pointer.click: add \"listener\" to $log\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let item = h.find("screens/s.dsn#s/list/item");
    h.click(item);
    assert_eq!(h.state(s, "log"), texts(&["list", "listener"]));
}

/// 06 §4.7 item 6, §4.10 item 3: listeners hear T's lifecycle events right
/// after T's own keys. A listener being unmounted with T hears T's
/// `lifecycle.destroy` until its own unmount detaches it (07 §8.4 item 3),
/// so a thing never hears its own `lifecycle.destroy`.
#[test]
fn listeners_hear_lifecycle_events() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  interaction.pointer.click: set $open = false\n  \
             state.local: { $log: list<text> = [], $open = true }\n\n  thing watcher\n    \
             events.listen.panel.lifecycle.create: add \"heard create\" to $log\n    \
             events.listen.panel.lifecycle.destroy: add \"heard destroy\" to $log\n    \
             events.listen.panel.lifecycle.mount: add \"heard mount\" to $log\n    \
             events.listen.panel.lifecycle.suspend(end): add \"heard resume\" to $log\n\n  thing panel\n    \
             events.listen.inner.lifecycle.destroy: add \"panel heard inner\" to $log\n    \
             events.listen.panel.lifecycle.destroy: add \"panel heard itself\" to $log\n    \
             existence.mounted: $open\n    lifecycle.create: add \"create\" to $log\n    \
             lifecycle.destroy: add \"destroy\" to $log\n    lifecycle.mount: add \"mount\" to $log\n    \
             lifecycle.suspend(end): add \"resume\" to $log\n\n    thing inner\n      \
             lifecycle.destroy: add \"inner\" to $log\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.state(s, "log"), texts(&["create", "heard create", "mount", "heard mount"]));
    for suspended in [true, false] {
        let update = EnvironmentUpdate { suspended: Some(suspended), ..Default::default() };
        h.rt.environment_task(&mut *h.host, 2_000.0, &update);
    }
    h.click(s);
    let Value::List(log) = h.state(s, "log") else { panic!() };
    assert_eq!(
        Value::list(log[4..].to_vec()),
        texts(&["resume", "heard resume", "inner", "panel heard inner", "destroy", "heard destroy"])
    );
    assert!(h.diagnostics().is_empty());
}

#[test]
fn a_disabled_inputs_commit_still_runs_when_asked() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $done = false }\n\n  thing field\n    existence.enabled: false\n    \
             input.type: line\n    input.commit: set $done = true\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let field = h.find("screens/s.dsn#s/field");
    let event = Event::ontology("input.commit").unwrap();
    let host = &mut *h.host;
    h.rt.begin_task(host, TaskKind::Input { activation: false }, 2_000.0);
    h.rt.dispatch(host, field, &event, &Payload::none());
    h.rt.end_task(host);
    assert_eq!(h.state(s, "done"), Value::Boolean(false), "a disabled thing's input keys do not run");
    let host = &mut *h.host;
    h.rt.begin_task(host, TaskKind::Input { activation: false }, 2_100.0);
    h.rt.dispatch_to_disabled(host, field, &event, &Payload::none());
    h.rt.end_task(host);
    assert_eq!(h.state(s, "done"), Value::Boolean(true));
}

/// 06 §4.8 item 2, §9.3 item 2: an ontology event a built-in queues joins
/// the emit queue behind the events its dispatch emitted, one level deeper
/// than that dispatch (1 outside one), and EMIT_DEPTH holds for it. The
/// queue hands it back so its built-ins run; what they queue is one level
/// deeper again.
#[test]
fn built_in_events_share_the_emit_queue() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  events.custom: [note, ping]\n  events.on.note: add \"note\" to $log\n  \
             events.on.ping: [\n    increment $n,\n    emit ping,\n  ]\n  \
             state.local: { $log: list<text> = [], $n = 0 }\n\n  thing field\n    input.type: line\n    \
             input.commit: [\n      add \"commit\" to $log,\n      emit ping,\n    ]\n    \
             interaction.keyboard.key: emit note\n    manipulation.clipboard.copy: prevent\n    \
             manipulation.clipboard.paste: add \"paste\" to $log\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let field = h.find("screens/s.dsn#s/field");
    let commit = Event::ontology("input.commit").unwrap();
    let fields = Payload::record(record(&[
        ("value", Value::text("v")),
        ("cause", Value::symbol("enter")),
        ("changed", Value::Boolean(true)),
    ]));
    let host = &mut *h.host;
    h.rt.begin_task(host, TaskKind::Input { activation: true }, 2_000.0);
    h.rt.dispatch(host, field, &Event::ontology("interaction.keyboard.key").unwrap(), &Payload::none());
    // Enter's built-in commits after the press's own emits.
    h.rt.enqueue(field, &commit, &fields);
    let queued = h.rt.drain_emits(host).unwrap();
    assert_eq!((queued.target, &queued.event, &queued.payload), (field, &commit, &fields));
    assert_eq!(h.rt.drain_emits(host), None);
    h.rt.end_task(host);
    assert_eq!(h.state(s, "log"), texts(&["note", "commit"]));
    assert_eq!(h.state(s, "n"), Value::Number(31.0), "the commit is at depth 1");
    assert_eq!(codes(&mut h), ["R7203"]);

    // Clipboard commands from the Edit menu, outside a dispatch.
    let host = &mut *h.host;
    h.rt.begin_task(host, TaskKind::Input { activation: true }, 3_000.0);
    h.rt.enqueue(field, &Event::ontology("manipulation.clipboard.copy").unwrap(), &Payload::none());
    h.rt.enqueue(field, &Event::ontology("manipulation.clipboard.paste").unwrap(), &Payload::none());
    let copy = h.rt.drain_emits(host).unwrap();
    assert!(copy.outcome.prevented, "the copy's built-ins are cancelled");
    let paste = h.rt.drain_emits(host).unwrap();
    assert!(!paste.outcome.prevented && paste.outcome.consumed);
    // An event the paste's built-ins queue is one level deeper.
    h.rt.enqueue(field, &commit, &fields);
    assert!(h.rt.drain_emits(host).is_some());
    assert_eq!(h.rt.drain_emits(host), None);
    h.rt.end_task(host);
    assert_eq!(h.state(s, "n"), Value::Number(61.0), "the commit is at depth 2");
    assert_eq!(codes(&mut h), ["R7203"]);
}

/// 06 §4.11 item 7, §9.3 items 3 and 5: a queued commit of an input that is
/// disabled runs its keys only for a session that ended because the input
/// became disabled.
#[test]
fn a_queued_commit_of_a_disabled_input_runs_when_asked() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $n = 0 }\n\n  thing field\n    existence.enabled: false\n    \
             input.type: line\n    input.commit: increment $n\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    let field = h.find("screens/s.dsn#s/field");
    let event = Event::ontology("input.commit").unwrap();
    let host = &mut *h.host;
    h.rt.begin_task(host, TaskKind::Layout, 2_000.0);
    h.rt.enqueue(field, &event, &Payload::none());
    h.rt.enqueue_to_disabled(field, &event, &Payload::none());
    assert!(h.rt.drain_emits(host).is_some());
    assert!(h.rt.drain_emits(host).is_some());
    assert_eq!(h.rt.drain_emits(host), None);
    h.rt.end_task(host);
    assert_eq!(h.state(s, "n"), Value::Number(1.0));
}

/// 07 §7.2–§7.3: values that read geometry follow layout changes; a watcher
/// on geometry asks for a layout task.
#[test]
fn layout_readouts_drive_values_and_watchers() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  appearance.border.radius: self.interaction.pointer.hovered ? 12 : none\n  \
             content.text.value: \"{self.geometry.space.bounds(viewport).width}\"\n  \
             logic.when(self.geometry.space.bounds(viewport).width > 100): set $wide = true\n  \
             state.local: { $wide = false }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("0"), "never laid out");
    h.host = Box::new(BoxHost { x: 0.0, y: 0.0, width: 200.0, height: 50.0 });
    assert!(h.rt.mark_layout_changed(&mut *h.host));
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("200"));
    let host = &mut *h.host;
    h.rt.begin_task(host, TaskKind::Layout, 2_000.0);
    h.rt.end_task(host);
    assert_eq!(h.state(s, "wide"), Value::Boolean(true));
    assert_eq!(h.leaf(s, "appearance.border.radius.top-start"), Value::Number(0.0));
    assert!(h.rt.set_readout(&mut *h.host, s, "interaction.pointer.hovered", Value::Boolean(true)));
    assert_eq!(h.leaf(s, "appearance.border.radius.top-start"), Value::Number(12.0));
}

/// schema/00 §7.3: a typography token's tracking reaches
/// `content.text.tracking`; a `%` tracking stays a length.
#[test]
fn a_typography_token_sets_tracking() {
    let package = package(
        "s",
        &[
            (
                "variables/type.dsn",
                "variables type: { size: length, tracking: length }\n  body: { size: 16, tracking: 2 }\n  \
                 wide: { size: 12, tracking: 5% }\n",
            ),
            (
                "screens/s.dsn",
                "thing s\n  thing a\n    content.text: var(type.body)\n\n  thing b\n    content.text: var(type.wide)\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let a = h.find("screens/s.dsn#s/a");
    let b = h.find("screens/s.dsn#s/b");
    assert_eq!(h.leaf(a, "content.text.size"), Value::Number(16.0));
    assert_eq!(h.leaf(a, "content.text.tracking"), Value::Number(2.0));
    assert_eq!(h.leaf(b, "content.text.tracking"), Value::Length { px: 0.0, pct: 5.0 });
    assert!(h.diagnostics().is_empty(), "{:?}", h.diagnostics());
}

/// schema/05 M3: a transition token sets duration, delay and easing; a
/// leaf line (coverage 1) wins over the composite line (coverage 3).
#[test]
fn a_transition_token_sets_its_leaves_and_a_leaf_line_wins() {
    let package = package(
        "s",
        &[
            (
                "variables/motion.dsn",
                "variables motion: { duration: duration, delay: duration, easing: desen::Easing }\n  \
                 quick: { duration: 150ms, delay: 20ms, easing: ease-out }\n",
            ),
            (
                "screens/s.dsn",
                "thing s\n  thing a\n    motion.transition: var(motion.quick)\n\n  \
                 thing b\n    motion.transition: var(motion.quick)\n    motion.transition.duration: 0ms\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let a = h.find("screens/s.dsn#s/a");
    let b = h.find("screens/s.dsn#s/b");
    assert_eq!(h.leaf(a, "motion.transition.duration"), Value::Duration(150.0));
    assert_eq!(h.leaf(a, "motion.transition.delay"), Value::Duration(20.0));
    assert_eq!(h.leaf(a, "motion.transition.easing"), Value::symbol("ease-out"));
    assert_eq!(h.leaf(b, "motion.transition.duration"), Value::Duration(0.0));
    assert_eq!(h.leaf(b, "motion.transition.easing"), Value::symbol("ease-out"));
    assert!(h.diagnostics().is_empty(), "{:?}", h.diagnostics());
}

/// 10 §5.1: a diagnostic names the runtime identity and the file its
/// definition is written in, the template file for a template's inside.
#[test]
fn diagnostics_carry_runtime_identities_and_source_files() {
    let package = package(
        "s",
        &[
            (
                "templates/t.dsn",
                "thing t\n  structure.template: true\n  structure.parameters: { $zero: number = 0 }\n\n  \
                 thing inner\n    content.text.size: 1 / $zero\n",
            ),
            ("screens/s.dsn", "thing s\n  thing x\n    structure.instance: t\n    structure.each: [1, 2]\n"),
        ],
    );
    let mut h = Harness::launch(&package);
    let inner = h.find("screens/s.dsn#s/x[2]/.inner");
    let _ = h.leaf(inner, "content.text.size");
    let diagnostics = h.rt.take_diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    let d = &diagnostics[0];
    assert_eq!(d.code, "R7004");
    assert_eq!(d.file, "templates/t.dsn");
    assert_eq!(d.identity.as_deref(), Some("screens/s.dsn#s/x[2]/.inner"));
    assert_eq!(d.task, None, "a read outside a task");
}

#[test]
fn variable_part_references_follow_the_same_runtime_mode_and_aliases() {
    assert!(
        crate::syntax::parse_value("existence.opacity", "var(series.sizes, [0])").is_ok(),
        "native token part syntax"
    );
    let package = package(
        "s",
        &[
            (
                "variables/series.dsn",
                "variables series: list<number>\n  mode scheme: light | dark\n  sizes\n    light: [4, 8]\n    dark: [12]\n",
            ),
            (
                "variables/selected.dsn",
                "variables selected: number\n  mode scheme: light | dark\n  size\n    light: var(series.sizes, [1])\n    dark: var(series.sizes, [0])\n",
            ),
            (
                "screens/s.dsn",
                "thing s\n  state.local: { $dark = false }\n  state.mode: { scheme: $dark ? dark : light }\n  content.text.size: var(series.sizes, [0])\n  content.text.tracking: var(selected.size)\n  interaction.pointer.click: toggle $dark\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.leaf(s, "content.text.size"), Value::Number(4.0));
    assert_eq!(h.leaf(s, "content.text.tracking"), Value::Number(8.0));
    h.click(s);
    assert_eq!(h.leaf(s, "content.text.size"), Value::Number(12.0));
    assert_eq!(h.leaf(s, "content.text.tracking"), Value::Number(12.0));
    assert!(h.diagnostics().is_empty(), "{:?}", h.diagnostics());
}

#[test]
fn native_selection_membership_index_preserves_list_aliases_and_retires_real_owner() {
    for scale in [32, 128, 512] {
        let mut ids: Vec<_> = (0..scale).map(|i| format!("id{i}")).collect();
        ids.extend(["gone".to_string(), "id0".to_string()]);
        let literal = ids.iter().map(|id| format!("\"{id}\"")).collect::<Vec<_>>().join(", ");
        let mut source = format!(
            "thing s\n  state.local: {{ $show: boolean = true, $values: list<text> = [{literal}] }}\n  interaction.pointer.click: set $show = false\n\n  thing scope\n    existence.mounted: $show\n    manipulation.selection.mode: multiple\n    manipulation.selection.values: $values\n"
        );
        for i in 0..scale {
            source.push_str(&format!(
                "\n    thing row{i}\n      identity.id: \"id{i}\"\n      manipulation.selectable: true\n      state.derived: {{ $picked: boolean = self.manipulation.selected }}\n"
            ));
        }
        source
            .push_str("\n    thing extra\n      identity.id: \"id0\"\n      manipulation.selectable: true\n      state.derived: { $picked: boolean = self.manipulation.selected }\n");
        let design = package("s", &[("screens/s.dsn", &source)]);
        let mut h = Harness::launch(&design);
        let s = h.find("screens/s.dsn#s");
        for i in 0..scale {
            let row = h.find(&format!("screens/s.dsn#s/scope/row{i}"));
            assert_eq!(h.state(row, "picked"), Value::Boolean(true));
        }
        let authored = h.state(s, "values");
        assert_eq!(authored, Value::list(ids.iter().map(|id| Value::text(id)).collect()));
        let held = desen_counting_allocator::held();
        let aliases: [Value; 8] = std::array::from_fn(|_| authored.clone());
        assert_eq!(
            desen_counting_allocator::held(),
            held,
            "List aliases allocate neither another list nor another membership index"
        );
        drop(aliases);
        let mut counted = 0;
        h.rt.w.weigh_parts(&mut crate::base::hash::WordSet::default(), &mut |name, bytes| {
            if name == "selection scopes" {
                counted = bytes;
            }
        });
        assert!(counted > 0, "real membership owner must not be omitted from World accounting");
        let freed = h.rt.w.let_part_go("selection scopes");
        assert!(freed > 0, "dropping the actual owner releases native index allocations");
        assert!(counted >= freed, "World CountMost {counted} must cover allocator-released {freed}");
        let extra = h.find("screens/s.dsn#s/scope/extra");
        assert_eq!(h.state(extra, "picked"), Value::Boolean(true));
        h.click(s);
        let mut remaining = 0;
        h.rt.w.weigh_parts(&mut crate::base::hash::WordSet::default(), &mut |name, bytes| {
            if name == "selection scopes" {
                remaining = bytes;
            }
        });
        assert_eq!(remaining, 0, "final scope unmount retires its actual membership owner");
        assert_eq!(
            h.state(s, "values"),
            authored,
            "retirement never rewrites authored unknown/duplicate IDs"
        );
        assert!(h.diagnostics().is_empty(), "{:?}", h.diagnostics());
    }
}

// A1_PACKET23_RUNTIME_ALIAS_TESTS_BEGIN
fn assert_bind_runtime_prefix_isolation(parameters: &str) {
    let leaf = format!(
        "thing pair\n  interaction.pointer.click: set $part = 11\n  \
         structure.template: true\n  structure.parameters: {{ {parameters} }}\n"
    );
    let source = "thing s\n  interaction.pointer.press: set $part_key = $whole_key\n  \
                  interaction.pointer.release: [set $part_key = \"b\", set $nodes.b.count = 0]\n  \
                  state.local: { $nodes: map<{ count: number }> = { a: { count: 0 }, b: { count: 0 } }, $whole_key = \"a\", $part_key = \"b\" }\n  \
                  state.derived: { $first = $nodes.a.count, $second = $nodes.b.count }\n\n  \
                  thing widget\n    whole: $nodes[$whole_key]\n    part: $nodes[$part_key].count\n    structure.instance: pair\n";
    let fixture = package("s", &[("screens/s.dsn", source), ("templates/pair.dsn", &leaf)]);
    let mut h = Harness::launch(&fixture);
    assert!(h.diagnostics().is_empty());
    let root = h.find("screens/s.dsn#s");
    let widget = h.find("screens/s.dsn#s/widget");
    h.click(widget);
    assert!(h.diagnostics().is_empty(), "different target paths must remain writable");
    assert_eq!(h.state(root, "first"), Value::Number(0.0));
    assert_eq!(h.state(root, "second"), Value::Number(11.0));
    h.fire(root, "interaction.pointer.press", Payload::none());
    assert!(h.diagnostics().is_empty());
    assert_eq!(h.state(widget, "part"), Value::Number(0.0));
    h.click(widget);
    assert_eq!(
        h.state(root, "first"),
        Value::Number(0.0),
        "a converged descendant bind write changed the whole bind's location"
    );
    assert!(codes(&mut h).contains(&"R7002".to_string()));
    h.fire(root, "interaction.pointer.release", Payload::none());
    assert!(h.diagnostics().is_empty());
    assert_eq!(h.state(root, "second"), Value::Number(0.0));
    h.click(widget);
    assert!(h.diagnostics().is_empty());
    assert_eq!(h.state(root, "second"), Value::Number(11.0));
    assert_eq!(h.state(root, "first"), Value::Number(0.0));
}

#[test]
fn bind_runtime_prefix_before_descendant_preserves_the_other_parameter() {
    assert_bind_runtime_prefix_isolation("$whole: bind any = 0, $part: bind number = 0");
}

#[test]
fn bind_runtime_descendant_before_prefix_preserves_the_other_parameter() {
    assert_bind_runtime_prefix_isolation("$part: bind number = 0, $whole: bind any = 0");
}

fn assert_bind_runtime_unresolved_peer(index: &str, absent: &str, code: &str) {
    let source = format!(
        "thing s\n  interaction.pointer.press: set $position = {absent}\n  \
         interaction.pointer.release: set $position = 1\n  \
         state.local: {{ $rows: list<{{ count: number }}> = [{{ count: 0 }}, {{ count: 0 }}], $position = 1 }}\n  \
         state.derived: {{ $first = $rows[0].count }}\n\n  thing widget\n    \
         left: $rows[0].count\n    right: $rows[{index}].count\n    structure.instance: pair\n"
    );
    let fixture = package(
        "s",
        &[
            ("screens/s.dsn", source.as_str()),
            (
                "templates/pair.dsn",
                "thing pair\n  interaction.pointer.click: set $left = 7\n  \
                 structure.template: true\n  structure.parameters: { $left: bind number = 0, $right: bind number = 0 }\n",
            ),
        ],
    );
    let mut h = Harness::launch(&fixture);
    assert!(h.diagnostics().is_empty());
    let root = h.find("screens/s.dsn#s");
    let widget = h.find("screens/s.dsn#s/widget");
    assert_eq!(h.state(widget, "right"), Value::Number(0.0));
    h.fire(root, "interaction.pointer.press", Payload::none());
    assert!(h.diagnostics().is_empty());
    h.click(widget);
    assert_eq!(
        h.state(root, "first"),
        Value::Number(0.0),
        "a peer's failed target resolution cannot authorize an unchecked bind write"
    );
    assert!(codes(&mut h).contains(&code.to_string()));
    h.fire(root, "interaction.pointer.release", Payload::none());
    assert!(h.diagnostics().is_empty());
    h.click(widget);
    assert!(h.diagnostics().is_empty());
    assert_eq!(h.state(root, "first"), Value::Number(7.0));
}

#[test]
fn bind_runtime_uncertain_peer_resolution_refuses_the_write_and_recovers() {
    assert_bind_runtime_unresolved_peer("1 / $position", "0", "R7004");
}

#[test]
fn bind_runtime_missing_peer_in_the_same_cell_refuses_the_write_and_recovers() {
    assert_bind_runtime_unresolved_peer("$position", "9", "R7002");
}
