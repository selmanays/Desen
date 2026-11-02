//! How the runtime alone scales with the length of a keyed list (07 §9):
//! launch, and a task that edits, appends to or replaces a list of N
//! records shown by N template instances. No layout reads any leaf, so
//! this is the reconciliation, the reactive graph and the live-cell count
//! (07 §16) on their own. `cargo test --release -p desen-core
//! measure_keyed_list -- --ignored --nocapture` prints the times.

use super::*;

const ROOT: &str = "screens/shop.dsn#shop";

fn shop(n: usize) -> Package {
    let screen = format!(
        "thing shop\n  state.local: {{\n    $gen: number = 0,\n    \
         $items: list<Product> = map(range({n}), $i -> {{ id: \"p{{$i}}\", title: \"Product {{$i}}\" }}),\n  \
         }}\n\n  \
         thing edit\n    interaction.pointer.click: [\n      \
         set $items[{last}].title = \"Edited {{$gen}}\",\n      set $gen = $gen + 1,\n    ]\n\n  \
         thing append\n    interaction.pointer.click: [\n      \
         add {{ id: \"a{{$gen}}\", title: \"Added\" }} to $items,\n      set $gen = $gen + 1,\n    ]\n\n  \
         thing replace\n    interaction.pointer.click: [\n      set $gen = $gen + 1,\n      \
         set $items = map(range({n}), $i -> {{ id: \"g{{$gen}}-{{$i}}\", title: \"Fresh {{$i}}\" }}),\n    ]\n\n  \
         thing card\n    title: $item.title\n    structure.instance: card\n    \
         structure.each: $items as $item key $item.id\n",
        last = n - 1
    );
    package(
        "shop",
        &[
            ("types.dsn", "type Product key id\n  id: text\n  title: text\n"),
            (
                "templates/card.dsn",
                "thing card\n  structure.template: true\n  structure.parameters: { $title: text = \"\" }\n\n  \
                 thing label\n    content.text.value: $title\n",
            ),
            ("screens/shop.dsn", &screen),
        ],
    )
}

/// Initial checkpoints and an equal recomputed source use the copies
/// already in source order without rebuilding the same key index (07 §9).
#[test]
fn unchanged_each_sources_do_not_rebuild_their_key_indices() {
    let document = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $revision = 0, $size = 32 }\n  \
             interaction.pointer.click: increment $revision\n  \
             interaction.pointer.double-click: increment $size\n\n  \
             thing row\n    structure.each: $revision >= 0 ? range($size) : [] as $item, $index\n    \
             content.text.value: \"{$item}:{$index}\"\n\n  \
             thing plain\n    structure.each: $revision >= 0 ? range($size) : []\n",
        )],
    );
    mount::take_source_entry_indices();
    mount::take_source_copy_reads();
    let mut h = Harness::launch(&document);
    assert_eq!(mount::take_source_entry_indices(), 2, "each source is indexed only when first mounted");
    assert_eq!(mount::take_source_copy_reads(), 0, "the just-applied source needs no copy scan");
    let root = h.find("screens/s.dsn#s");
    let original = h.rt.children(root);
    let (_, task) = h.click(root);
    assert_eq!(mount::take_source_entry_indices(), 0, "equal source results need no second index");
    assert_eq!(mount::take_source_copy_reads(), 0, "equal source results need no copy scan");
    assert_eq!(h.rt.children(root), original);
    assert_eq!(task.follow_ups, 0);
    let first = h.find("screens/s.dsn#s/row[0]");
    assert_eq!(h.leaf(first, "content.text.value"), Value::text("0:0"));
    h.fire(root, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.rt.children(root).len(), 66);
    assert!(original.iter().all(|thing| h.rt.is_mounted(*thing)));
    let added = h.find("screens/s.dsn#s/row[32]");
    assert_eq!(h.leaf(added, "content.text.value"), Value::text("32:32"));
    assert!(h.diagnostics().is_empty());
}

/// The median time of `reps` clicks on a control.
fn time_clicks(h: &mut Harness, control: &str, reps: usize) -> f64 {
    let thing = h.find(&format!("{ROOT}/{control}"));
    let mut times: Vec<f64> = (0..reps)
        .map(|_| {
            let start = std::time::Instant::now();
            h.click(thing);
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

#[test]
#[ignore = "measurement"]
fn measure_keyed_list() {
    for n in [1_000, 3_000, 10_000] {
        let package = shop(n);
        let start = std::time::Instant::now();
        let mut h = Harness::launch(&package);
        let launch = start.elapsed().as_secs_f64() * 1000.0;
        let things = h.rt.things().len();
        assert_eq!(things, 4 + 2 * n, "the root, three controls, and two things per card");
        let edit = time_clicks(&mut h, "edit", 5);
        let append = time_clicks(&mut h, "append", 5);
        let replace = time_clicks(&mut h, "replace", 3);
        assert_eq!(h.rt.things().len(), things, "the appended cards went with the replace");
        assert!(h.diagnostics().is_empty());
        println!(
            "n={n:<6} launch {launch:9.2} ms  edit {edit:8.2} ms  append {append:8.2} ms  \
             replace (new keys) {replace:9.2} ms"
        );
    }
}

// BASE-compatible behavioral regressions; same bodies on both producers.

fn lazy_source(declarations: &str) -> Package {
    let source = format!(
        "thing s\n  state.local: {{ $base = 7, $observed = 0, $created: text = uid() }}\n  \
         state.history: {{ $base }}\n  \
         interaction.pointer.click: [increment $base, let $zero = $base - $base, set $base = 1 / $zero]\n  \
         interaction.pointer.double-click: increment $base\n  \
         interaction.pointer.context: undo $base\n  \
         logic.when($base, changes): increment $observed\n{declarations}"
    );
    package("s", &[("screens/s.dsn", &source)])
}

#[test]
fn unused_pure_derived_declarations_wait_for_their_first_actual_read() {
    let mut baseline = Harness::launch(&lazy_source(""));
    let baseline_root = baseline.find("screens/s.dsn#s");
    let created = baseline.state(baseline_root, "created");
    let baseline_nodes = baseline.rt.g.len();
    let mut h =
        Harness::launch(&lazy_source("  state.derived: { $next = $base + 1, $unused = $base * 3 }\n"));
    assert_eq!(
        h.rt.g.len(),
        baseline_nodes,
        "unread pure declarations must not eagerly allocate Graph nodes at mount"
    );
    // Only the first read creates the requested native declaration cache.
    let root = h.find("screens/s.dsn#s");
    let before = h.rt.oracle_observation();
    assert_eq!(h.state(root, "next"), Value::Number(8.0));
    assert_eq!(h.rt.g.len(), baseline_nodes + 1);
    assert_eq!(h.state(root, "next"), Value::Number(8.0));
    assert_eq!(h.rt.g.len(), baseline_nodes + 1, "repeat reads reuse the same native node");
    {
        let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
        let mut scope = scope::Scope {
            cx: &mut cx,
            g: &mut h.rt.g,
            site: world::Site::Thing(root, LayerKind::Own),
            event: None,
            tokens: Default::default(),
        };
        assert!(scope.find_decl("unused").is_some());
        assert_eq!(
            scope.g.len(),
            baseline_nodes + 1,
            "classifying a readonly declaration is not a value read"
        );
        assert_eq!(
            crate::eval::Env::state_of(&mut scope, &Value::Thing(root), "unused").unwrap(),
            Value::Number(21.0),
            "thing.$state resolves the same fixed lexical declaration"
        );
    }
    assert_eq!(h.rt.g.len(), baseline_nodes + 2);
    assert_eq!(
        h.rt.oracle_observation(),
        before,
        "cache construction must not consume uid/time or mutate the semantic source subtotal"
    );
    h.click(root);
    assert_eq!(h.state(root, "base"), Value::Number(7.0), "the failing handler rolls back its write");
    assert_eq!(h.state(root, "next"), Value::Number(8.0), "the cached read observes restored cells");
    assert_eq!(h.state(root, "observed"), Value::Number(0.0));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7004")));
    h.fire(root, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(root, "next"), Value::Number(9.0));
    assert_eq!(h.state(root, "observed"), Value::Number(1.0));
    h.fire(root, "interaction.pointer.context", Payload::none());
    assert_eq!(h.state(root, "next"), Value::Number(8.0));
    assert_eq!(h.state(root, "created"), created, "mount's actual uid identity remains unchanged");
    assert!(h.diagnostics().is_empty());
}

#[test]
fn unused_template_derived_caches_do_not_multiply_across_each_mounts() {
    fn design(derived: &str) -> Package {
        let template = format!(
            "thing row\n  structure.template: true\n  structure.parameters: {{ $base: number = 0 }}\n  \
             state.local: {{ $created: text = uid() }}\n{derived}"
        );
        package(
            "s",
            &[
                (
                    "screens/s.dsn",
                    "thing s\n\n  thing row\n    base: $item\n    structure.instance: row\n    structure.each: range(32) as $item, $index\n",
                ),
                ("templates/row.dsn", &template),
            ],
        )
    }
    let baseline = Harness::launch(&design(""));
    let mut h = Harness::launch(&design("  state.derived: { $twice = $base * 2, $next = $base + 1 }\n"));
    assert_eq!(
        h.rt.g.len(),
        baseline.rt.g.len(),
        "32 real mounted instances cannot create 64 unread derived Graph nodes"
    );
    assert_eq!(
        h.rt.oracle_observation(),
        baseline.rt.oracle_observation(),
        "all mounts, parameters and authored local uid initialization remain real and ordered"
    );
    let row = h.find("screens/s.dsn#s/row[17]");
    let other = h.find("screens/s.dsn#s/row[18]");
    // Isolate Derived cache allocation from the independently lazy parameter
    // caches its expressions really read. Keep every original +1/+2 assertion.
    assert_eq!(h.state(row, "base"), Value::Number(17.0));
    assert_eq!(h.state(other, "base"), Value::Number(18.0));
    let before = h.rt.g.len();
    assert_eq!(h.state(row, "twice"), Value::Number(34.0));
    assert_eq!(h.rt.g.len(), before + 1, "one lexical template declaration in one actual instance");
    assert_eq!(h.state(row, "twice"), Value::Number(34.0));
    assert_eq!(h.rt.g.len(), before + 1);
    assert_eq!(h.state(other, "next"), Value::Number(19.0));
    assert_eq!(h.rt.g.len(), before + 2, "another instance has independent declaration storage");
    assert!(h.diagnostics().is_empty());
}

fn lazy_parameter_fixture(count: usize, cold: bool) -> Package {
    let cold = if cold { ", $cold: number = 42" } else { "" };
    let template = format!(
        "thing pair\n  structure.template: true\n  structure.parameters: {{ $first: bind number = 0, $second: bind number = 0, $signal: number = 0{cold} }}\n  state.local: {{ $id: text = uid(), $changes = 0 }}\n  logic.when($signal, changes): increment $changes\n  interaction.pointer.click: increment $first\n"
    );
    let source = format!(
        "thing s\n  state.local: {{ $values: list<number> = [0, 0], $selected = 1, $signal = 7, $ready = 0, $created = 0 }}\n  interaction.pointer.press: set $selected = 0\n  interaction.pointer.release: set $selected = 1\n  interaction.pointer.double-click: [set $signal = 8, increment $ready by 64]\n\n  thing row\n    structure.instance: pair\n    structure.each: range({count}) as $item key $item\n    first: $values[0]\n    second: $values[$selected]\n    signal: $item < $ready ? $signal : 7\n    lifecycle.create: increment $created\n"
    );
    package("s", &[("screens/s.dsn", &source), ("templates/pair.dsn", &template)])
}

#[test]
fn unread_parameter_addresses_wait_for_real_consumers_without_changing_mount_watch_or_bind() {
    for count in [1, 32, 128] {
        let mut normal = Harness::launch(&lazy_parameter_fixture(count, false));
        let mut h = Harness::launch(&lazy_parameter_fixture(count, true));
        assert!(normal.diagnostics().is_empty() && h.diagnostics().is_empty());
        assert_eq!(
            h.rt.g.len(),
            normal.rt.g.len(),
            "an extra unread parameter cannot allocate a Graph cache in every mounted copy"
        );
        let root = h.find("screens/s.dsn#s");
        let baseline_root = normal.find("screens/s.dsn#s");
        assert_eq!(h.state(root, "created"), Value::Number(count as f64));
        assert_eq!(normal.state(baseline_root, "created"), Value::Number(count as f64));
        for index in 0..count {
            let identity = format!("screens/s.dsn#s/row[{index}]");
            let row = h.find(&identity);
            let baseline_row = normal.find(&identity);
            assert_eq!(h.state(row, "id"), normal.state(baseline_row, "id"));
            assert_eq!(h.state(row, "changes"), Value::Number(0.0));
        }
        let row = h.find("screens/s.dsn#s/row[0]");
        let observation = h.rt.oracle_observation();
        let nodes = h.rt.g.len();
        {
            let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
            let scope = scope::Scope {
                cx: &mut cx,
                g: &mut h.rt.g,
                site: world::Site::Thing(row, LayerKind::Template),
                event: None,
                tokens: Default::default(),
            };
            assert!(scope.find_decl("cold").is_some());
            assert_eq!(scope.g.len(), nodes, "classifying a parameter does not read its value");
        }
        assert_eq!(h.state(row, "cold"), Value::Number(42.0));
        assert_eq!(h.rt.g.len(), nodes + 1, "only one actual parameter cache is materialized");
        assert_eq!(h.state(row, "cold"), Value::Number(42.0));
        assert_eq!(h.rt.g.len(), nodes + 1, "repeat reads reuse its native address");
        assert_eq!(h.rt.oracle_observation(), observation, "cache creation has no source/UID/watch effect");
        // Each real task changes at most 64 watchers. The original 128-row
        // scale and every watch assertion stay under FOLLOW_UP_TRANSACTIONS=100.
        for _ in 0..count.div_ceil(64) {
            h.fire(root, "interaction.pointer.double-click", Payload::none());
        }
        assert_eq!(h.state(row, "signal"), Value::Number(8.0));
        for index in 0..count {
            let row = h.find(&format!("screens/s.dsn#s/row[{index}]"));
            assert_eq!(h.state(row, "changes"), Value::Number(1.0));
        }
        h.click(row);
        assert_eq!(h.state(root, "values"), Value::list(vec![Value::Number(1.0), Value::Number(0.0)]));
        h.fire(root, "interaction.pointer.press", Payload::none());
        h.click(row);
        assert_eq!(h.state(root, "values"), Value::list(vec![Value::Number(1.0), Value::Number(0.0)]));
        assert!(h.diagnostics().iter().any(|diagnostic| diagnostic.starts_with("R7002 ")));
        h.fire(root, "interaction.pointer.release", Payload::none());
        h.click(row);
        assert_eq!(h.state(root, "values"), Value::list(vec![Value::Number(2.0), Value::Number(0.0)]));
        assert!(h.diagnostics().is_empty());
    }
}

#[test]
fn eager_parameter_control_materializes_real_addresses_without_evaluating_or_consuming_uid() {
    let mut normal = Harness::launch(&lazy_parameter_fixture(32, true));
    let mut eager = Harness::launch(&lazy_parameter_fixture(32, true));
    assert!(normal.diagnostics().is_empty() && eager.diagnostics().is_empty());
    // Isolate parameter addresses from independently lazy each aliases.
    // Both modes read the same real sources before the parameter-only count.
    for index in 0..32 {
        let identity = format!("screens/s.dsn#s/row[{index}]");
        let normal_row = normal.find(&identity);
        let eager_row = eager.find(&identity);
        assert_eq!(normal.state(normal_row, "item"), eager.state(eager_row, "item"));
        assert_eq!(normal.state(normal_row, "index"), eager.state(eager_row, "index"));
    }
    let nodes = normal.rt.g.len();
    let before = eager.rt.oracle_observation();
    eager.rt.oracle_materialize_declarations();
    assert_eq!(
        eager.rt.g.len(),
        nodes + 32 * 3,
        "the watch read signal, while the eager control materializes both bind arguments and cold"
    );
    assert_eq!(
        eager.rt.oracle_observation(),
        before,
        "address allocation cannot evaluate or mutate a source"
    );
    eager.rt.oracle_materialize_declarations();
    assert_eq!(eager.rt.g.len(), nodes + 32 * 3);
    let row = normal.find("screens/s.dsn#s/row[0]");
    let other = eager.find("screens/s.dsn#s/row[0]");
    assert_eq!(normal.state(row, "cold"), eager.state(other, "cold"));
    assert_eq!(normal.state(row, "id"), eager.state(other, "id"));
    assert_eq!(normal.rt.g.len(), nodes + 1);
    assert_eq!(normal.rt.oracle_observation(), eager.rt.oracle_observation());

    // The actual embedded-entry argument owner can change before or after
    // its first consumer; a cold address must not retain a launch-time value.
    let package = package(
        "entry",
        &[("screens/entry.dsn", "thing entry\n  structure.parameters: { $cold: number = 1 }\n")],
    );
    let mut source = Runtime::with_source_entry(
        &package,
        &[],
        &crate::check::Context::default(),
        [91; 32],
        None,
        Record::new(),
    )
    .unwrap();
    source.launch(&mut NoHost, LaunchOptions::headless(7, 1_000.0));
    let root = source.find("screens/entry.dsn#entry").unwrap();
    // Establish the existing independent root-mode source before measuring
    // parameter cache allocation during later Source argument updates.
    source.source_options(&mut NoHost, Record::new(), Record::new(), 1_008.0);
    let cold_nodes = source.g.len();
    let arguments = |value| [(Rc::from("cold"), Value::Number(value))].into_iter().collect::<Record>();
    source.source_options(&mut NoHost, arguments(17.0), Record::new(), 1_016.0);
    assert_eq!(source.g.len(), cold_nodes, "a changed unused Source argument does not materialize it");
    assert_eq!(source.state(&mut NoHost, root, "cold"), Some(Value::Number(17.0)));
    let warm_nodes = source.g.len();
    assert_eq!(warm_nodes, cold_nodes + 1);
    source.source_options(&mut NoHost, arguments(23.0), Record::new(), 1_032.0);
    assert_eq!(source.state(&mut NoHost, root, "cold"), Some(Value::Number(23.0)));
    assert_eq!(source.g.len(), warm_nodes, "a changed warm Source argument invalidates its same cache");
    assert!(source.take_diagnostics().is_empty());
}

fn lazy_index_fixture(count: usize, declared_index: bool) -> Package {
    // 03 §8.2: `as $item` implicitly names BOTH item and index. A real
    // no-index control must use a custom element alias.
    let item = if declared_index { "$item" } else { "$entry" };
    let aliases = if declared_index { "$item, $position" } else { item };
    let position = if declared_index { "$position" } else { item };
    let source = format!(
        "thing s\n  state.local: {{ $items: list<number> = range({count}), $observed = -1, $watch = false, $zero = 0 }}\n  state.history: {{ $items }}\n  interaction.pointer.double-click: set $items = reverse($items)\n  interaction.pointer.context: undo $items\n  interaction.pointer.wheel: set $watch = true\n  interaction.pointer.press: [set $items = reverse($items), set $observed = 1 / $zero]\n\n  thing row\n    structure.each: $items as {aliases} key {item}\n    state.local: {{ $id: text = uid(), $changes = 0 }}\n    logic.when($watch ? ({item} == 0 ? {position} : -1) : -1, changes): increment $changes\n    interaction.pointer.click: set $observed = {position}\n"
    );
    package("s", &[("screens/s.dsn", &source)])
}

#[test]
fn unused_each_index_cells_wait_for_their_first_real_read_without_losing_source_values() {
    for count in [32, 128, 512] {
        let mut baseline = Harness::launch(&lazy_index_fixture(count, false));
        let mut h = Harness::launch(&lazy_index_fixture(count, true));
        assert!(baseline.diagnostics().is_empty() && h.diagnostics().is_empty());
        assert_eq!(
            h.rt.g.len(),
            baseline.rt.g.len(),
            "an unread declared index cannot allocate a Graph cell per mounted copy at {count}"
        );
        let root = h.find("screens/s.dsn#s");
        let mut ids = Vec::new();
        for item in 0..count {
            let identity = format!("screens/s.dsn#s/row[{item}]");
            let row = h.find(&identity);
            let original = baseline.find(&identity);
            let uid = h.state(row, "id");
            assert_eq!(uid, baseline.state(original, "id"));
            ids.push(uid);
        }
        // Source/index values must move even before any index Graph cache
        // exists. A later read receives the real current keyed ordinal.
        h.fire(root, "interaction.pointer.double-click", Payload::none());
        let row = h.find("screens/s.dsn#s/row[17]");
        let classification_nodes = h.rt.g.len();
        {
            let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
            let scope = scope::Scope {
                cx: &mut cx,
                g: &mut h.rt.g,
                site: world::Site::Thing(row, LayerKind::Own),
                event: None,
                tokens: Default::default(),
            };
            assert!(scope.find_decl("position").is_some());
            assert_eq!(scope.g.len(), classification_nodes, "classification is not an alias value read");
        }
        let observation = h.rt.oracle_observation();
        let nodes = h.rt.g.len();
        assert_eq!(h.state(row, "position"), Value::Number((count - 18) as f64));
        assert_eq!(h.rt.g.len(), nodes + 1, "only the actual read materializes an index cell");
        assert_eq!(h.state(row, "position"), Value::Number((count - 18) as f64));
        assert_eq!(h.rt.g.len(), nodes + 1);
        assert_eq!(h.rt.oracle_observation(), observation, "a cache address is not semantic source state");
        h.click(row);
        assert_eq!(h.state(root, "observed"), Value::Number((count - 18) as f64));
        // Only the actual item-zero watcher reads its index. One watcher per
        // task stays under the unchanged follow-up budget at every scale.
        h.fire(root, "interaction.pointer.wheel", Payload::none());
        let watched = h.find("screens/s.dsn#s/row[0]");
        assert_eq!(h.state(watched, "changes"), Value::Number(1.0));
        h.fire(root, "interaction.pointer.context", Payload::none());
        assert_eq!(h.state(row, "position"), Value::Number(17.0));
        assert_eq!(h.state(watched, "position"), Value::Number(0.0));
        assert_eq!(h.state(watched, "changes"), Value::Number(2.0));
        h.fire(root, "interaction.pointer.double-click", Payload::none());
        assert_eq!(h.state(row, "position"), Value::Number((count - 18) as f64));
        assert_eq!(h.state(watched, "changes"), Value::Number(3.0));
        h.fire(root, "interaction.pointer.press", Payload::none());
        assert_eq!(h.state(row, "position"), Value::Number((count - 18) as f64));
        assert_eq!(h.state(watched, "changes"), Value::Number(3.0));
        assert!(h.diagnostics().iter().any(|d| d.starts_with("R7004")));
        let committed = h.rt.oracle_observation();
        h.rt.oracle_evict_caches();
        assert_eq!(h.rt.oracle_observation(), committed, "eviction cannot drop the real future index value");
        assert_eq!(h.state(row, "position"), Value::Number((count - 18) as f64));
        h.click(row);
        assert_eq!(h.state(watched, "changes"), Value::Number(3.0));
        for (item, uid) in ids.into_iter().enumerate() {
            let row = h.find(&format!("screens/s.dsn#s/row[{item}]"));
            assert_eq!(h.state(row, "id"), uid, "keyed reorder/history cannot remount an index owner");
        }
        assert_eq!(h.rt.children(root).len(), count);
    }

    // A map's real index is its text key, never a fabricated numeric ordinal.
    let document = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $items: map<number> = { a: 1, b: 2 } }\n  interaction.pointer.click: set $items = { b: 2, a: 1 }\n\n  thing row\n    structure.each: $items as $item, $position\n    state.local: { $id: text = uid() }\n",
        )],
    );
    let mut h = Harness::launch(&document);
    let root = h.find("screens/s.dsn#s");
    let children = h.rt.children(root);
    let a = children[0];
    let b = children[1];
    let id_a = h.state(a, "id");
    let id_b = h.state(b, "id");
    h.click(root);
    assert_eq!(h.rt.children(root), vec![b, a]);
    assert_eq!(h.state(a, "position"), Value::text("a"));
    assert_eq!(h.state(b, "position"), Value::text("b"));
    assert_eq!(h.state(a, "id"), id_a);
    assert_eq!(h.state(b, "id"), id_b);
    assert!(h.diagnostics().is_empty());
}

#[test]
fn unused_each_items_defer_only_the_graph_address_and_keep_real_source_state() {
    let cold = |count| {
        package(
            "s",
            &[(
                "screens/s.dsn",
                &format!(
                    "thing s\n  state.local: {{ $items: list<number> = range({count}) }}\n\n  thing row\n    structure.each: $items as $entry key $entry\n"
                ),
            )],
        )
    };
    for count in [32, 128, 512] {
        let baseline = Harness::launch(&cold(0));
        let mut h = Harness::launch(&cold(count));
        assert!(h.diagnostics().is_empty());
        assert_eq!(
            h.rt.g.len(),
            baseline.rt.g.len(),
            "unread item values are Copy-owned sources, not one Graph cell per copy at {count}"
        );
        let root = h.find("screens/s.dsn#s");
        assert_eq!(h.rt.children(root).len(), count);
        let row = h.find("screens/s.dsn#s/row[17]");
        let nodes = h.rt.g.len();
        {
            let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
            let scope = scope::Scope {
                cx: &mut cx,
                g: &mut h.rt.g,
                site: world::Site::Thing(row, LayerKind::Own),
                event: None,
                tokens: Default::default(),
            };
            assert!(scope.find_decl("entry").is_some());
            assert_eq!(scope.g.len(), nodes, "classifying an alias cannot create its cache");
        }
        let semantic = h.rt.oracle_observation();
        assert_eq!(h.state(row, "entry"), Value::Number(17.0));
        assert_eq!(h.rt.g.len(), nodes + 1, "the first real read creates exactly one address");
        assert_eq!(h.state(row, "entry"), Value::Number(17.0));
        assert_eq!(h.rt.g.len(), nodes + 1);
        assert_eq!(h.rt.oracle_observation(), semantic);
        h.rt.oracle_materialize_declarations();
        assert_eq!(h.rt.g.len(), nodes + count, "eager mode materializes every real item source");
        assert_eq!(h.rt.oracle_observation(), semantic);
        h.rt.oracle_evict_caches();
        assert_eq!(h.rt.g.len(), nodes, "eviction retires addresses, never the source values");
        assert_eq!(h.rt.oracle_observation(), semantic);
        assert_eq!(h.state(row, "entry"), Value::Number(17.0));
        assert_eq!(h.rt.g.len(), nodes + 1);
    }

    let document = package(
        "s",
        &[
            ("types.dsn", "type Row key id\n  id: number\n  value: number\n"),
            (
                "screens/s.dsn",
                r#"thing s
  state.local: {
    $items: list<Row> = [{ id: 0, value: 0 }, { id: 1, value: 1 }],
    $watch = false, $seen = -1, $zero = 0,
  }
  state.history: { $items }
  interaction.pointer.click: set $items[id: 1].value = 42
  interaction.pointer.double-click: set $items = reverse($items)
  interaction.pointer.context: undo $items
  interaction.pointer.wheel: set $watch = true
  interaction.pointer.press: [set $items[0].value = 99, set $seen = 1 / $zero]

  thing row
    structure.each: $items as $item key $item.id
    state.local: { $created: text = uid(), $changes = 0 }
    logic.when($watch ? $item.value : -1, changes): increment $changes
    interaction.pointer.click: [set $seen = $item.value, stop]
"#,
            ),
        ],
    );
    let mut h = Harness::launch(&document);
    let root = h.find("screens/s.dsn#s");
    let a = h.find("screens/s.dsn#s/row[0]");
    let b = h.find("screens/s.dsn#s/row[1]");
    let id_a = h.state(a, "created");
    let id_b = h.state(b, "created");
    h.click(root); // The copy's source changes before the first item-alias read.
    let semantic = h.rt.oracle_observation();
    h.click(b);
    assert_eq!(h.state(root, "seen"), Value::Number(42.0));
    assert_ne!(h.rt.oracle_observation(), semantic, "the real handler wrote $seen");
    h.fire(root, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.rt.children(root), vec![b, a]);
    assert_eq!(h.state(a, "created"), id_a);
    assert_eq!(h.state(b, "created"), id_b);
    h.fire(root, "interaction.pointer.wheel", Payload::none());
    assert_eq!(h.state(b, "changes"), Value::Number(1.0));
    h.fire(root, "interaction.pointer.context", Payload::none());
    assert_eq!(h.rt.children(root), vec![a, b]);
    assert_eq!(h.state(b, "changes"), Value::Number(1.0));
    h.fire(root, "interaction.pointer.context", Payload::none());
    h.click(b);
    assert_eq!(h.state(root, "seen"), Value::Number(1.0));
    assert_eq!(h.state(b, "changes"), Value::Number(2.0));
    h.fire(root, "interaction.pointer.press", Payload::none());
    h.click(b);
    assert_eq!(h.state(root, "seen"), Value::Number(1.0));
    assert_eq!(h.state(b, "changes"), Value::Number(2.0));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7004")));
    let semantic = h.rt.oracle_observation();
    h.rt.oracle_evict_caches();
    assert_eq!(h.rt.oracle_observation(), semantic);
    h.click(b);
    assert_eq!(h.state(root, "seen"), Value::Number(1.0));
    assert_eq!(h.state(b, "created"), id_b);

    let gated = package(
        "s",
        &[
            ("types.dsn", "type Row key id\n  id: number\n  value: number\n"),
            (
                "screens/s.dsn",
                r#"thing s
  state.local: { $items: list<Row> = [{ id: 0, value: 0 }, { id: 1, value: 1 }], $created = 0 }
  interaction.pointer.click: set $items[id: 0].value = 1
  interaction.pointer.double-click: set $items[id: 0].value = 0

  thing row
    structure.each: $items as $item key $item.id
    existence.mounted: $item.value > 0
    state.local: { $id: text = uid() }
    lifecycle.create: increment $created
"#,
            ),
        ],
    );
    let mut h = Harness::launch(&gated);
    let root = h.find("screens/s.dsn#s");
    assert_eq!(h.state(root, "created"), Value::Number(1.0));
    assert!(h.rt.find("screens/s.dsn#s/row[0]").is_none());
    let kept = h.find("screens/s.dsn#s/row[1]");
    let kept_uid = h.state(kept, "id");
    h.click(root);
    let first = h.find("screens/s.dsn#s/row[0]");
    let first_uid = h.state(first, "id");
    assert_eq!(h.state(root, "created"), Value::Number(2.0));
    h.fire(root, "interaction.pointer.double-click", Payload::none());
    assert!(!h.rt.is_mounted(first));
    h.click(root);
    let again = h.find("screens/s.dsn#s/row[0]");
    assert_ne!(h.state(again, "id"), first_uid);
    assert_eq!(h.state(root, "created"), Value::Number(3.0));
    assert_eq!(h.state(kept, "id"), kept_uid);
    assert!(h.diagnostics().is_empty());
}
fn native_cache_fixture() -> Harness {
    let mut h = Harness::launch(&package(
        "s",
        &[(
            "screens/s.dsn",
            r#"thing s
  state.local: { $base = 3, $created: text = uid(), $ticks = 0, $changes = 0 }
  state.history: { $base }
  state.derived: { $cold: text = uid() }
  content.text.value: "{$base}"
  existence.enabled: $base >= 0
  interaction.pointer.click: increment $base
  interaction.pointer.context: undo $base
  logic.when($base, changes): increment $changes
  lifecycle.mount: after 1000ms do increment $ticks
"#,
        )],
    ));
    assert!(h.diagnostics().is_empty());
    h
}

#[test]
fn eager_oracle_materializes_native_leaf_and_effective_addresses_without_reading_values() {
    let mut h = native_cache_fixture();
    let root = h.find("screens/s.dsn#s");
    let leaf = Leaf::of("content.text.value").unwrap();
    let enabled = Leaf::of("existence.enabled").unwrap();
    let slot = {
        let t = h.rt.w.thing(root).unwrap();
        h.rt.w.program.def(t.def).unwrap().leaves.slot(leaf).unwrap()
    };
    assert!(h.rt.w.thing(root).unwrap().leaves.get(slot).is_none());
    let presence = h.rt.w.thing(root).unwrap().leaves.presence();
    let created = h.state(root, "created");
    let timers: Vec<_> = h.rt.action_timers(1000.0).into_iter().map(|t| (t.id, t.due.to_bits())).collect();
    assert_eq!(timers.len(), 1);
    let semantic = h.rt.oracle_observation();
    props::take_computations();
    let mut running = crate::engine::running::Running::from_runtime(h.rt);
    crate::engine::program::Program::oracle_materialize_declarations(&mut running);
    let rt = running.runtime_mut();
    let t = rt.w.thing(root).unwrap();
    let node = t.leaves.get(slot).expect("eager mode must materialize the real native Leaf address");
    assert!(rt.g.contains(node));
    let effective = *t.effective.get(&enabled).expect("the actual native Effective address is also eager");
    assert!(rt.g.contains(effective));
    assert_eq!(t.leaves.presence(), presence, "addresses must not invent the first-read source fact");
    assert!(props::take_computations().is_empty(), "eager mode constructs addresses without evaluating them");
    assert_eq!(rt.oracle_observation(), semantic);
    assert_eq!(rt.state(&mut *h.host, root, "created").unwrap(), created);
    assert_eq!(rt.state(&mut *h.host, root, "ticks").unwrap(), Value::Number(0.0));
    assert_eq!(rt.state(&mut *h.host, root, "changes").unwrap(), Value::Number(0.0));
    assert_eq!(
        rt.action_timers(1000.0).into_iter().map(|t| (t.id, t.due.to_bits())).collect::<Vec<_>>(),
        timers
    );
    assert_eq!(rt.leaf(&mut *h.host, root, leaf), Value::text("3"));
    assert_eq!(rt.effective(&mut *h.host, root, enabled), Value::Boolean(true));
    assert!(rt.take_diagnostics().is_empty());
}

#[test]
fn evict_oracle_retires_leaf_and_effective_addresses_but_preserves_real_sources() {
    let mut h = native_cache_fixture();
    let root = h.find("screens/s.dsn#s");
    let leaf = Leaf::of("content.text.value").unwrap();
    let enabled = Leaf::of("existence.enabled").unwrap();
    assert_eq!(h.leaf(root, "content.text.value"), Value::text("3"));
    assert_eq!(h.rt.effective(&mut *h.host, root, enabled), Value::Boolean(true));
    let (slot, node, effective, presence, locals) = {
        let t = h.rt.w.thing(root).unwrap();
        let slot = h.rt.w.program.def(t.def).unwrap().leaves.slot(leaf).unwrap();
        (
            slot,
            t.leaves.get(slot).unwrap(),
            t.effective[&enabled],
            t.leaves.presence().unwrap(),
            t.own.locals.clone(),
        )
    };
    let created = h.state(root, "created");
    let timers: Vec<_> = h.rt.action_timers(1000.0).into_iter().map(|t| (t.id, t.due.to_bits())).collect();
    assert_eq!(timers.len(), 1);
    let semantic = h.rt.oracle_observation();
    let mut running = crate::engine::running::Running::from_runtime(h.rt);
    crate::engine::program::Program::oracle_evict_caches(&mut running);
    let rt = running.runtime_mut();
    assert!(!rt.g.contains(node), "eviction must retire the actual cached Leaf address");
    assert!(!rt.g.contains(effective), "eviction must retire the actual cached Effective address");
    assert_eq!(rt.w.thing(root).unwrap().leaves.presence(), Some(presence));
    assert!(rt.g.contains(presence));
    assert!(locals.into_iter().all(|id| rt.g.contains(id)), "real state cells are not caches");
    assert_eq!(rt.oracle_observation(), semantic);
    assert_eq!(
        rt.action_timers(1000.0).into_iter().map(|t| (t.id, t.due.to_bits())).collect::<Vec<_>>(),
        timers
    );
    assert_eq!(rt.leaf(&mut *h.host, root, leaf), Value::text("3"));
    assert_eq!(rt.effective(&mut *h.host, root, enabled), Value::Boolean(true));
    let t = rt.w.thing(root).unwrap();
    assert_ne!(t.leaves.get(slot), Some(node), "the real read builds a new generation of the address");
    assert_ne!(t.effective.get(&enabled), Some(&effective));
    rt.dispatch_event(
        &mut *h.host,
        TaskKind::Input { activation: true },
        1016.0,
        root,
        &Event::ontology("interaction.pointer.click").unwrap(),
        &Payload::none(),
    );
    assert_eq!(rt.state(&mut *h.host, root, "base").unwrap(), Value::Number(4.0));
    assert_eq!(rt.state(&mut *h.host, root, "changes").unwrap(), Value::Number(1.0));
    rt.dispatch_event(
        &mut *h.host,
        TaskKind::Input { activation: true },
        1032.0,
        root,
        &Event::ontology("interaction.pointer.context").unwrap(),
        &Payload::none(),
    );
    assert_eq!(rt.state(&mut *h.host, root, "base").unwrap(), Value::Number(3.0));
    assert_eq!(rt.state(&mut *h.host, root, "created").unwrap(), created);
    assert_eq!(rt.state(&mut *h.host, root, "ticks").unwrap(), Value::Number(0.0));
    assert!(rt.take_diagnostics().is_empty());
}
