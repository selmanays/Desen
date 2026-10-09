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
