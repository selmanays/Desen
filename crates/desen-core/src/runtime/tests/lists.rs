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
