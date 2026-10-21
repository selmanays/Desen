//! Architecture measurements (docs/tests.md). Authored designs of different
//! shapes, each at more than one scale, go through the whole engine: load
//! (read, check and compile), launch (mount and the frames until they
//! settle), ten clicks on one control (each click's task writes a target
//! value and a counter) and a quiet frame. Every step reports its time next
//! to counts that do not depend on the machine: things mounted and the
//! parts and damage of the frames (for the clicks, of the first one).
//! Memory is the thread's allocator count (desen-counting-allocator) after
//! load, launch and the clicks, less the count when the run began, taken
//! with the test's own buffers gone, and what is left once the engine goes;
//! only the first run's counts are printed. It includes the thread-local
//! caches the run filled (compiled documents, shaped text) and counts
//! requested bytes, not the allocator's own overhead; it is neither what
//! was held before the run, the engine's byte room nor the process's
//! resident memory. A digest of the load reply and every tick output lets
//! two builds show they behave the same; every step must also pass its own
//! checks: no diagnostic, a launch that paints, a click that writes its
//! value, frames that settle.
//! No step has a time limit: times are reported as distributions, not
//! judged. Every case and its repeats run in one process on one test
//! thread; a new engine does not empty the process's caches, so runs may
//! share them, and no run is made in a separate cold process. Every time
//! includes the counting allocator's own cost. No application made with
//! Desen is measured here. Run in release:
//! `cargo test --release -p desen-core --lib architecture_metrics -- --ignored --nocapture`.

use super::*;
use crate::base::sha256::{Sha256, to_hex};

/// The screen's runtime identity and its control that writes one value.
const HOME: &str = "screens/home.dsn#home";

/// A keyed list of `n` cards; each card is a template instance with one
/// text. The control edits the title of the middle card.
fn list(n: usize) -> Vec<(String, String)> {
    let home = format!(
        "thing home\n  state.local: {{\n    $gen: number = 0,\n    \
         $items: list<Item> = map(range({n}), $i -> {{ id: \"i{{$i}}\", title: \"Item {{$i}}\" }}),\n  }}\n\n  \
         thing bump\n    geometry.size: 20\n    appearance.fill.color: #3366FF\n    \
         interaction.pointer.click: [\n      set $items[{mid}].title = \"Edited {{$gen}}\",\n      set $gen = $gen + 1,\n    ]\n\n  \
         thing rows\n    geometry.size.height: fill\n    scroll.scrollable: true\n\n    \
         thing card\n      title: $item.title\n      structure.instance: card\n      \
         structure.each: $items as $item\n",
        mid = n / 2
    );
    vec![
        ("types.dsn".into(), "type Item key id\n  id: text\n  title: text\n".into()),
        (
            "templates/card.dsn".into(),
            "thing card\n  structure.template: true\n  structure.parameters: { $title: text = \"\" }\n  \
             layout.distribution.padding: 4\n\n  thing label\n    content.text.value: $title\n"
                .into(),
        ),
        ("screens/home.dsn".into(), home),
    ]
}

/// The same list with cards of seven things: fills, borders, two texts and
/// a nested group, so the cost per mounted thing shows apart from the cost
/// per list entry.
fn rich_list(n: usize) -> Vec<(String, String)> {
    let mut files = list(n);
    files[1].1 = "thing card\n  structure.template: true\n  structure.parameters: { $title: text = \"\" }\n  \
                  layout.flow: horizontal\n  layout.distribution.gap: 4\n  layout.distribution.padding: 4\n  \
                  appearance.border.width: 1\n  appearance.border.color: #DDDDDD\n\n  \
                  thing swatch\n    geometry.size: 12\n    appearance.fill.color: #FF9900\n\n  \
                  thing texts\n    layout.distribution.gap: 2\n\n    \
                  thing label\n      content.text.value: $title\n\n    \
                  thing detail\n      content.text.value: \"{count($title)} letters\"\n      content.text.size: 10\n\n  \
                  thing badge\n    layout.distribution.padding: 2\n    appearance.fill.color: #EEEEEE\n\n    \
                  thing mark\n      content.text.value: \"#\"\n"
        .into();
    files
}

/// `n` numbers, few things: derived values over the whole list. The control
/// changes one number, so the change is the derived work alone.
fn derived(n: usize) -> Vec<(String, String)> {
    let home = format!(
        "thing home\n  state.local: {{ $gen: number = 0, $values: list<number> = range({n}) }}\n  state.derived: {{\n    \
         $even = filter($values, $v -> mod($v, 2) == 0),\n    $labels = map($even, $v -> \"v{{$v}}\"),\n    \
         $summary = \"{{count($labels)}} even of {{count($values)}}\",\n  }}\n\n  \
         thing bump\n    geometry.size: 20\n    appearance.fill.color: #3366FF\n    \
         interaction.pointer.click: [\n      set $values[0] = ($values[0] ?? 0) + 1,\n      set $gen = $gen + 1,\n    ]\n\n  \
         thing summary\n    content.text.value: $summary\n"
    );
    vec![("screens/home.dsn".into(), home)]
}

/// The archive of a package with the manifest and `files`.
fn archive(files: &[(String, String)]) -> Vec<u8> {
    use crate::base::archive::{Archive, Entry};
    let mut entries = vec![Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() }];
    entries.extend(
        files.iter().map(|(path, text)| Entry { path: path.clone(), bytes: text.as_bytes().to_vec() }),
    );
    Archive::from_entries(entries).unwrap().to_bytes()
}

/// Milliseconds since `start`.
fn ms(start: std::time::Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// Median, 90th percentile and largest of some times.
fn spread(mut times: Vec<f64>) -> String {
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
    format!("{:.2}/{:.2}/{:.2}", at(0.5), at(0.9), times[times.len() - 1])
}

/// Ticks until a tick gives no frame; the outputs, in order. A design that
/// does not settle within 16 ticks fails.
fn settle(engine: &mut Engine, t: &mut f64) -> Vec<TickOutput> {
    let mut outs = Vec::new();
    loop {
        assert!(outs.len() < 16, "the frames did not settle within 16 ticks");
        *t += 16.0;
        let out = tick(engine, *t);
        let quiet = out.frame.is_none();
        outs.push(out);
        if quiet {
            return outs;
        }
    }
}

/// Checks that no output carries a diagnostic and adds them to the digest;
/// called outside every timed span.
fn record(digest: &mut Sha256, outs: &[TickOutput]) {
    for out in outs {
        assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
        digest.update(format!("{out:?}").as_bytes());
    }
}

/// The value the click wrote, read back from the state it wrote: the middle
/// card's title for a list, the first number for the derived design.
fn written(engine: &mut Engine, i: usize) {
    let field = |value: Option<&Value>, name: &str| match value {
        Some(Value::Record(record)) => record.get(name).cloned(),
        _ => None,
    };
    match engine.state(HOME, "items") {
        Some(Value::List(items)) => {
            let middle = items.get(items.len() / 2);
            assert_eq!(
                field(middle, "title"),
                Some(Value::text(&format!("Edited {i}"))),
                "the middle card's title"
            );
        }
        _ => {
            let Some(Value::List(values)) = engine.state(HOME, "values") else {
                panic!("a list design or a derived one")
            };
            assert_eq!(values.first(), Some(&Value::Number((i + 1) as f64)), "the first number");
        }
    }
}

/// What one run of a design at one scale measured. Bytes are the thread's
/// allocator count since the run began.
struct Run {
    load: f64,
    launch: f64,
    changes: Vec<f64>,
    quiet: f64,
    things: usize,
    launch_parts: usize,
    change_parts: usize,
    change_damage: usize,
    held_loaded: isize,
    held_launched: isize,
    held_changed: isize,
    residual: isize,
    digest: String,
}

/// One engine through load, launch, `changes` clicks on the control and a
/// quiet tick; then it goes. Each count of held bytes is taken with the
/// test's outputs and digest text dropped and less the count when the run
/// began, so it is what the engine and the thread-local caches the run
/// filled hold (the archive too, if the engine keeps it); `residual` is
/// what the thread still holds after the engine went.
fn run(files: &[(String, String)], changes: usize) -> Run {
    let mut digest = Sha256::new();
    let mut times = Vec::with_capacity(changes);
    let base = desen_counting_allocator::held();
    let held = || desen_counting_allocator::held() - base;
    let mut engine = Engine::new();
    let message = Message {
        t: 1.0,
        body: MessageBody::Load(Load { archive: archive(files), hash: None, bindings: None }),
    };
    let start = std::time::Instant::now();
    let reply = engine.send(message);
    let load = ms(start);
    let Reply::Load(result) = &reply else { panic!("a load result: {reply:?}") };
    assert!(result.ok && result.diagnostics.is_empty(), "{:#?}", result.diagnostics);
    digest.update(format!("{reply:?}").as_bytes());
    drop(reply);
    let held_loaded = held();
    let mut t = 2.0;
    let start = std::time::Instant::now();
    engine.send(launch(t, 800.0, 600.0));
    let outs = settle(&mut engine, &mut t);
    let launch = ms(start);
    assert!(outs.iter().any(|o| o.frame.is_some()), "the launch paints");
    record(&mut digest, &outs);
    let launch_parts = outs.iter().map(|o| frame_parts(o).len()).sum();
    drop(outs);
    let things = engine.pipeline().things().count();
    let held_launched = held();
    let bump = engine.find(&format!("{HOME}/bump")).expect("the control");
    let rect = engine.bounds(bump).expect("the control is laid out");
    let (x, y) = ((rect.x + rect.width / 2.0) as f32, (rect.y + rect.height / 2.0) as f32);
    let (mut change_parts, mut change_damage) = (0, 0);
    for i in 0..changes {
        t += 100.0;
        let start = std::time::Instant::now();
        click(&mut engine, t, 2 * i as u64 + 1, x, y);
        let outs = settle(&mut engine, &mut t);
        times.push(ms(start));
        record(&mut digest, &outs);
        assert_eq!(engine.state(HOME, "gen"), Some(Value::Number((i + 1) as f64)), "the click ran");
        written(&mut engine, i);
        if i == 0 {
            change_parts = outs.iter().map(|o| frame_parts(o).len()).sum();
            change_damage = outs.iter().filter_map(|o| o.frame.as_ref()).map(|f| f.damage.len()).sum();
        }
    }
    let held_changed = held();
    t += 16.0;
    let start = std::time::Instant::now();
    let out = tick(&mut engine, t);
    let quiet = ms(start);
    record(&mut digest, std::slice::from_ref(&out));
    assert!(out.frame.is_none() && out.diagnostics.is_empty(), "a quiet tick paints and reports nothing");
    drop(out);
    drop(engine);
    let residual = held();
    Run {
        load,
        launch,
        changes: times,
        quiet,
        things,
        launch_parts,
        change_parts,
        change_damage,
        held_loaded,
        held_launched,
        held_changed,
        residual,
        digest: to_hex(&digest.finish())[..16].to_string(),
    }
}

#[test]
#[ignore = "measurement; run in release mode"]
#[allow(clippy::print_stdout)]
fn architecture_metrics() {
    type Design = fn(usize) -> Vec<(String, String)>;
    let designs: [(&str, Design, &[usize]); 3] = [
        ("list", list, &[1_000, 10_000]),
        ("rich-list", rich_list, &[1_000, 10_000]),
        ("derived", derived, &[10_000, 100_000]),
    ];
    println!(
        "design n | ms med/p90/max: load launch change quiet | things, parts launch/change, damage | \
         thread KiB: loaded launched changed, residual after drop | digest"
    );
    for (name, design, scales) in designs {
        for &n in scales {
            let files = design(n);
            // Three runs: times as distributions; counts and digests must agree.
            let runs: Vec<Run> = (0..3).map(|_| run(&files, 10)).collect();
            for r in &runs[1..] {
                assert_eq!(r.digest, runs[0].digest, "{name} {n}: the same messages gave different outputs");
                assert_eq!(
                    (r.things, r.launch_parts, r.change_parts),
                    (runs[0].things, runs[0].launch_parts, runs[0].change_parts)
                );
            }
            let r = &runs[0];
            let changes: Vec<f64> = runs.iter().flat_map(|r| r.changes.iter().copied()).collect();
            let kib = |b: isize| b as f64 / 1024.0;
            println!(
                "{name:<10} {n:<7} | {} {} {} {} | {} {}/{} {} | {:.0} {:.0} {:.0} {:.0} | {}",
                spread(runs.iter().map(|r| r.load).collect()),
                spread(runs.iter().map(|r| r.launch).collect()),
                spread(changes),
                spread(runs.iter().map(|r| r.quiet).collect()),
                r.things,
                r.launch_parts,
                r.change_parts,
                r.change_damage,
                kib(r.held_loaded),
                kib(r.held_launched),
                kib(r.held_changed),
                kib(r.residual),
                r.digest,
            );
        }
    }
}
