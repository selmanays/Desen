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

/// A measured layout subtotal, separate from RSS and complete engine room.
fn layout_heap_bounds(engine: &Engine) -> (usize, usize) {
    use crate::base::bytes::Count;
    let mut seen = crate::base::hash::WordSet::default();
    let least = engine.pipeline().tree().retained_heap_bytes(Count::Least, &mut seen)
        + engine.pipeline().layout().retained_heap_bytes(Count::Least, &mut seen);
    seen.clear();
    let most = engine.pipeline().tree().retained_heap_bytes(Count::Most, &mut seen)
        + engine.pipeline().layout().retained_heap_bytes(Count::Most, &mut seen);
    (least, most)
}

/// Pipeline intermediate owners, excluding text/fonts and paint/frame owners.
fn pipeline_heap_bounds(engine: &Engine) -> (usize, usize) {
    use crate::base::bytes::Count;
    let mut seen = crate::base::hash::WordSet::default();
    let least = engine.pipeline().intermediate_heap_bytes(Count::Least, &mut seen);
    seen.clear();
    let most = engine.pipeline().intermediate_heap_bytes(Count::Most, &mut seen);
    (least, most)
}

fn paint_heap_bounds(pipeline: &Pipeline) -> (usize, usize) {
    use crate::base::bytes::Count;
    let mut seen = crate::base::hash::WordSet::default();
    let least = pipeline.paint_record_heap_bytes(Count::Least, &mut seen);
    seen.clear();
    let most = pipeline.paint_record_heap_bytes(Count::Most, &mut seen);
    (least, most)
}

/// Real rows and descendants with disjoint ids at every requested scale.
struct PerformanceRows {
    scene: Rc<RefCell<Fake>>,
    rows: Vec<ThingId>,
    inners: Vec<ThingId>,
}

impl PerformanceRows {
    fn row(&self, index: usize) -> ThingId {
        self.rows[index]
    }

    fn inner(&self, index: usize) -> ThingId {
        self.inners[index]
    }
}

fn performance_rows(count: u64, row_height: f64) -> PerformanceRows {
    assert!(count > 0);
    let row_start = 3_u64;
    let inner_start = row_start.checked_add(count).expect("fixture id range");
    let end = inner_start.checked_add(count).expect("fixture id range");
    // [3, count+3) and [count+3, 2*count+3) cannot intersect.
    assert!(row_start < inner_start && inner_start < end);
    let scene = rows_scene(0);
    let count_usize = usize::try_from(count).expect("fixture size");
    let mut rows = Vec::with_capacity(count_usize);
    let mut inners = Vec::with_capacity(count_usize);
    {
        let mut fake = scene.borrow_mut();
        fake.set(2, "scroll.virtualization", Value::Boolean(true));
        for index in 0..count {
            let row = row_start + index;
            let inner = inner_start + index;
            fake.add(row, Some(2), &[]);
            fake.each(row, 1);
            fake.add(
                inner,
                Some(row),
                &[("geometry.size.width", n(10.0)), ("geometry.size.height", n(row_height))],
            );
            rows.push(row);
            inners.push(inner);
        }
        let ids: std::collections::BTreeSet<_> = fake.things.iter().map(|thing| thing.id).collect();
        assert_eq!(ids.len(), fake.things.len(), "fixture has duplicate native thing ids");
        assert_eq!(fake.things.len(), 2 + 2 * count_usize);
        let mut previous = std::collections::BTreeSet::new();
        for thing in &fake.things {
            assert!(
                thing.parent.is_none_or(|parent| previous.contains(&parent)),
                "fixture parent is absent or listed after its child"
            );
            assert!(previous.insert(thing.id));
        }
        for (&row, &inner) in rows.iter().zip(&inners) {
            assert!(
                fake.things
                    .iter()
                    .any(|thing| thing.id == row && thing.parent == Some(2) && thing.each == Some(1))
            );
            assert!(fake.things.iter().any(|thing| thing.id == inner && thing.parent == Some(row)));
        }
    }
    PerformanceRows { scene, rows, inners }
}

/// Counts actual operations in the current thread, without a time budget.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Work {
    rows: usize,
    read_copies: usize,
    topology: usize,
    paint_leaves: usize,
    bounds: usize,
    draw_visits: usize,
    draw_prepares: usize,
    paint_order: [usize; 4],
    layout_sync: [usize; 2],
    group_sibling_visits: usize,
    dependency_snapshot_bytes: usize,
}

fn take_work() -> Work {
    Work {
        rows: Pipeline::take_row_reads(),
        read_copies: pipeline::take_read_copies(),
        topology: pipeline::take_topology_map_work(),
        paint_leaves: crate::engine::draw::take_paint_reads(),
        bounds: crate::engine::scene::take_bounds_calls(),
        draw_visits: crate::engine::draw::take_draw_visits(),
        draw_prepares: crate::engine::draw::take_draw_prepares(),
        paint_order: pipeline::take_paint_order_work(),
        layout_sync: crate::layout::Layout::take_synchronization_work(),
        group_sibling_visits: crate::layout::Layout::take_group_average_visits(),
        dependency_snapshot_bytes: crate::reactive::take_dependency_snapshot_bytes(),
    }
}

#[derive(Debug, Clone, Copy)]
enum OracleMode {
    Normal,
    EagerLayout,
    UncachedMeasurementsAndPaint,
}

impl OracleMode {
    fn engine(self) -> Engine {
        let mut engine = Engine::new();
        match self {
            Self::Normal => {}
            Self::EagerLayout => engine.pipeline.layout = crate::layout::Layout::oracle_reference(false),
            Self::UncachedMeasurementsAndPaint => {
                engine.pipeline.layout = crate::layout::Layout::oracle_reference(true);
            }
        }
        engine
    }

    fn before_message(self, engine: &mut Engine, message: &Message) {
        if matches!(self, Self::UncachedMeasurementsAndPaint) && matches!(&message.body, MessageBody::Tick) {
            // These are real diagnostic evictions, not a fresh Engine.
            // Last semantic/output baselines and all mutable state survive.
            engine.oracle_evict_caches();
        }
    }
}

fn oracle_step(engines: &mut [Engine; 3], message: Message, modes: [OracleMode; 3]) -> Reply {
    let mut replies = Vec::new();
    let mut snapshots = Vec::new();
    let mut semantic = Vec::new();
    for (engine, mode) in engines.iter_mut().zip(modes) {
        mode.before_message(engine, &message);
        replies.push(engine.send(message.clone()));
        snapshots.push(["gen", "items", "values", "show"].map(|name| engine.state(HOME, name)));
        let observed = engine.program.oracle_observation().expect("the real loaded runtime");
        assert_eq!(
            observed,
            engine.program.oracle_observation().expect("the same real runtime"),
            "a read-only observation changed its semantic sources",
        );
        semantic.push(observed);
    }
    for index in 1..3 {
        assert_eq!(semantic[0], semantic[index], "semantic sources at {message:?}: {:?}", modes[index]);
        // Reply::Tick includes the exact Frame, semantics diff, requests,
        // input results, schedule and diagnostics, not just a digest.
        assert_eq!(replies[0], replies[index], "{message:?}: {:?}", modes[index]);
        assert_eq!(snapshots[0], snapshots[index], "state at {message:?}: {:?}", modes[index]);
        assert_eq!(
            engines[0].pipeline().things().collect::<Vec<_>>(),
            engines[index].pipeline().things().collect::<Vec<_>>(),
        );
    }
    if let Reply::Tick(output) = &replies[0] {
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        for (engine, mode) in engines.iter().zip(modes) {
            let records = engine.pipeline().draws.iter().filter(|read| read.is_some()).count();
            // BASE fails here after the first hide: the old window's
            // allocation survives. Later trace steps are not BASE evidence.
            assert!(records <= engine.pipeline().painted.len(), "dormant paint cache in {mode:?}");
        }
    }
    replies.remove(0)
}

fn oracle_settle(
    engines: &mut [Engine; 3],
    t: &mut f64,
    modes: [OracleMode; 3],
) -> Vec<desen_frame::Request> {
    let mut requests = Vec::new();
    for _ in 0..16 {
        *t += 16.0;
        let reply = oracle_step(engines, Message { t: *t, body: MessageBody::Tick }, modes);
        if let Reply::Tick(output) = reply {
            requests.extend(output.requests);
            if output.frame.is_none() {
                return requests;
            }
        }
    }
    panic!("the oracle trace did not settle within 16 ticks");
}

#[test]
fn architecture_cache_trace_oracle_at_three_scales_and_modes() {
    type Design = fn(usize) -> Vec<(String, String)>;
    let modes = [OracleMode::Normal, OracleMode::EagerLayout, OracleMode::UncachedMeasurementsAndPaint];
    for design in [list as Design, rich_list, derived] {
        for scale in [32, 128, 512] {
            let mut files = design(scale);
            for (path, source) in &mut files {
                if path == "screens/home.dsn" {
                    *source = source
                        .replace("$gen: number = 0,", "$gen: number = 0, $show: boolean = true, $mountUid: text = uid(), $lastUid: text = \"\", $ticks: number = 0, $at: time?, $h: handle<map<file>>?, $seen: symbol = pending, $responses: number = 0,")
                        .replace("set $gen = $gen + 1,", "set $gen = $gen + 1,\n      set $show = not $show,\n      set $lastUid = uid(),\n      set $h = invoke system.directory.open(),")
                        .replace("thing rows\n", "thing rows\n    existence.visible: $show\n")
                        .replace("thing summary\n", "thing summary\n    existence.visible: $show\n");
                    if source.contains("  state.derived: {\n") {
                        *source = source.replace(
                            "  state.derived: {\n",
                            "  state.derived: {\n    $oracleClock = now(500ms), $oracleUnused = 1 / $gen,\n",
                        );
                    } else {
                        *source = source.replacen("thing home\n", "thing home\n  state.derived: { $oracleClock = now(500ms), $oracleUnused = 1 / $gen }\n", 1);
                    }
                    source.push_str("\n  logic.when($oracleClock, changes): [increment $ticks, set $at = now()]\n  network.response($h): [set $seen = event.status, increment $responses]\n");
                }
                if path == "templates/card.dsn" {
                    *source = source.replacen(
                        "thing card\n",
                        "thing card\n  state.local: { $mountUid: text = uid() }\n",
                        1,
                    );
                }
            }
            let mut engines = modes.map(OracleMode::engine);
            let reply = oracle_step(
                &mut engines,
                Message {
                    t: 1.0,
                    body: MessageBody::Load(Load { archive: archive(&files), hash: None, bindings: None }),
                },
                modes,
            );
            let Reply::Load(loaded) = reply else { panic!("load reply") };
            assert!(loaded.ok && loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
            oracle_step(&mut engines, launch(2.0, 480.0, 320.0), modes);
            let mut t = 2.0;
            oracle_settle(&mut engines, &mut t, modes);
            t = 499.0;
            oracle_step(&mut engines, Message { t, body: MessageBody::Tick }, modes);
            for engine in &mut engines {
                assert_eq!(engine.state(HOME, "ticks"), Some(n(0.0)));
                assert_eq!(engine.state(HOME, "at"), Some(Value::None));
            }
            t = 500.0;
            oracle_step(&mut engines, Message { t, body: MessageBody::Tick }, modes);
            oracle_settle(&mut engines, &mut t, modes);
            for engine in &mut engines {
                assert_eq!(engine.state(HOME, "ticks"), Some(n(1.0)));
                assert_eq!(engine.state(HOME, "at"), Some(Value::Time(500.0)));
            }
            let mut expected_rng = crate::base::rng::SplitMix64::new(7);
            let first_uid = expected_rng.next_uid();
            if files.iter().any(|(path, _)| path == "templates/card.dsn") {
                for _ in 0..scale {
                    expected_rng.next_uid();
                }
            }
            let mounts = engines[0].program.oracle_observation().unwrap().mount_seq;
            for engine in &mut engines {
                assert_eq!(engine.state(HOME, "mountUid"), Some(Value::Text(Rc::from(first_uid.as_str()))));
                assert_eq!(engine.program.oracle_observation().unwrap().rng_state, expected_rng.state());
            }
            let bump = engines[0].find(&format!("{HOME}/bump")).expect("the control");
            let rect = engines[0].bounds(bump).expect("the control is laid out");
            let (x, y) = ((rect.x + rect.width / 2.0) as f32, (rect.y + rect.height / 2.0) as f32);
            for edit in 0..4 {
                t += 100.0;
                oracle_step(&mut engines, press(t, edit * 2 + 1, PointerPhase::Down, x, y), modes);
                t += 0.1;
                oracle_step(&mut engines, press(t, edit * 2 + 2, PointerPhase::Up, x, y), modes);
                let requests = oracle_settle(&mut engines, &mut t, modes);
                let requests: Vec<_> = requests
                    .iter()
                    .filter_map(|request| {
                        if let desen_frame::Request::DirectoryOpen { id } = request {
                            Some(*id)
                        } else {
                            None
                        }
                    })
                    .collect();
                assert_eq!(requests.len(), 1, "one actual request per activation");
                t += 1.0;
                oracle_step(
                    &mut engines,
                    Message {
                        t,
                        body: MessageBody::Data(desen_frame::DataReply {
                            request: requests[0],
                            part: desen_frame::DataPart::End {
                                value: desen_frame::ReplyValue::Record(vec![]),
                            },
                        }),
                    },
                    modes,
                );
                oracle_settle(&mut engines, &mut t, modes);
                let uid = expected_rng.next_uid();
                for engine in &mut engines {
                    let observed = engine.program.oracle_observation().unwrap();
                    assert_eq!(observed.rng_state, expected_rng.state(), "layout/paint consumed uid()");
                    assert_eq!(observed.mount_seq, mounts, "visibility remounted authored things");
                    assert_eq!(engine.state(HOME, "lastUid"), Some(Value::Text(Rc::from(uid.as_str()))));
                    assert_eq!(engine.state(HOME, "gen"), Some(n((edit + 1) as f64)));
                    assert_eq!(engine.state(HOME, "responses"), Some(n((edit + 1) as f64)));
                    assert_eq!(engine.state(HOME, "seen"), Some(sym("success")));
                    written(engine, edit as usize);
                }
            }
        }
    }
}

#[test]
fn dormant_draw_walk_does_not_enter_hidden_descendants() {
    use crate::layout::{Direction, Size as LayoutSize};

    let mut visits = Vec::new();
    for descendants in [0_u64, 32, 128, 512] {
        let mut fake = Fake::default();
        fake.add(1, None, &[("geometry.size.width", n(240.0)), ("geometry.size.height", n(160.0))]);
        fake.add(2, Some(1), &[("existence.visible", Value::Boolean(false))]);
        for id in 3..descendants + 3 {
            fake.add(id, Some(2), &[]);
        }
        // Fixed descendants are still independent overlay starts, even
        // when their logical ancestor's visibility rejects their paint.
        fake.add(1_000_000, Some(2), &[("geometry.position", sym("fixed"))]);
        let mut scene = Shared(Rc::new(RefCell::new(fake)));
        let mut pipeline = Pipeline::new();
        let view = pipeline::View {
            viewport: LayoutSize::new(240.0, 160.0),
            density: 1.0,
            direction: Direction::Ltr,
        };
        let report = pipeline.layout_phase(&mut scene, &view, None, &mut |_, _| {});
        assert!(!report.overflowed);
        crate::engine::draw::take_draw_visits();
        pipeline.draw(&mut scene, &view, 1.0, None);
        visits.push(crate::engine::draw::take_draw_visits());
    }
    assert!(visits.iter().all(|&count| count == visits[0]), "hidden subtree was entered: {visits:?}");
}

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
    load_work: Work,
    launch_work: Work,
    change_work: Vec<Work>,
    quiet_work: Work,
    layout_loaded: (usize, usize),
    pipeline_loaded: (usize, usize),
    layout_launched: (usize, usize),
    pipeline_launched: (usize, usize),
    layout_changed: (usize, usize),
    pipeline_changed: (usize, usize),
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
    let mut change_work = Vec::with_capacity(changes);
    let base = desen_counting_allocator::held();
    let held = || desen_counting_allocator::held() - base;
    let mut engine = Engine::new();
    let message = Message {
        t: 1.0,
        body: MessageBody::Load(Load { archive: archive(files), hash: None, bindings: None }),
    };
    take_work();
    let start = std::time::Instant::now();
    let reply = engine.send(message);
    let load = ms(start);
    let load_work = take_work();
    let Reply::Load(result) = &reply else { panic!("a load result: {reply:?}") };
    assert!(result.ok && result.diagnostics.is_empty(), "{:#?}", result.diagnostics);
    digest.update(format!("{reply:?}").as_bytes());
    drop(reply);
    let held_loaded = held();
    let layout_loaded = layout_heap_bounds(&engine);
    let pipeline_loaded = pipeline_heap_bounds(&engine);
    let mut t = 2.0;
    take_work();
    let start = std::time::Instant::now();
    engine.send(launch(t, 800.0, 600.0));
    let outs = settle(&mut engine, &mut t);
    let launch = ms(start);
    let launch_work = take_work();
    assert!(outs.iter().any(|o| o.frame.is_some()), "the launch paints");
    record(&mut digest, &outs);
    let launch_parts = outs.iter().map(|o| frame_parts(o).len()).sum();
    drop(outs);
    let things = engine.pipeline().things().count();
    let held_launched = held();
    let layout_launched = layout_heap_bounds(&engine);
    let pipeline_launched = pipeline_heap_bounds(&engine);
    let bump = engine.find(&format!("{HOME}/bump")).expect("the control");
    let rect = engine.bounds(bump).expect("the control is laid out");
    let (x, y) = ((rect.x + rect.width / 2.0) as f32, (rect.y + rect.height / 2.0) as f32);
    let (mut change_parts, mut change_damage) = (0, 0);
    for i in 0..changes {
        t += 100.0;
        take_work();
        let start = std::time::Instant::now();
        click(&mut engine, t, 2 * i as u64 + 1, x, y);
        let outs = settle(&mut engine, &mut t);
        times.push(ms(start));
        change_work.push(take_work());
        record(&mut digest, &outs);
        assert_eq!(engine.state(HOME, "gen"), Some(Value::Number((i + 1) as f64)), "the click ran");
        written(&mut engine, i);
        if i == 0 {
            change_parts = outs.iter().map(|o| frame_parts(o).len()).sum();
            change_damage = outs.iter().filter_map(|o| o.frame.as_ref()).map(|f| f.damage.len()).sum();
        }
    }
    let held_changed = held();
    let layout_changed = layout_heap_bounds(&engine);
    let pipeline_changed = pipeline_heap_bounds(&engine);
    t += 16.0;
    take_work();
    let start = std::time::Instant::now();
    let out = tick(&mut engine, t);
    let quiet = ms(start);
    let quiet_work = take_work();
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
        load_work,
        launch_work,
        change_work,
        quiet_work,
        layout_loaded,
        pipeline_loaded,
        layout_launched,
        pipeline_launched,
        layout_changed,
        pipeline_changed,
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
            println!(
                "layout heap bounds {name} {n}: loaded {:?}; launched {:?}; changed {:?}",
                r.layout_loaded, r.layout_launched, r.layout_changed
            );
            println!(
                "pipeline intermediate heap bounds {name} {n}: loaded {:?}; launched {:?}; changed {:?}",
                r.pipeline_loaded, r.pipeline_launched, r.pipeline_changed
            );
            println!(
                "work {name} {n}: load {:?}; launch {:?}; changes {:?}; quiet {:?}",
                r.load_work, r.launch_work, r.change_work, r.quiet_work,
            );
        }
    }
}

/// Counts allocated leaf-value records, rather than the dense node index.
fn paint_records(pipeline: &Pipeline) -> usize {
    pipeline.draws.iter().filter(|read| read.is_some()).count()
}

#[test]
fn dormant_hidden_paint_records_are_released_at_three_scales() {
    use crate::layout::{Direction, Size as LayoutSize};

    for children in [32_u64, 128, 512] {
        let mut fake = Fake::default();
        fake.add(1, None, &[("geometry.size.width", n(240.0)), ("geometry.size.height", n(160.0))]);
        fake.add(2, Some(1), &[]);
        for id in 3..children + 3 {
            fake.add(
                id,
                Some(2),
                &[
                    ("geometry.size.width", n(10.0)),
                    ("geometry.size.height", n(10.0)),
                    ("appearance.fill.color", hex(0x336699)),
                ],
            );
        }
        let reads = Rc::new(std::cell::Cell::new(0));
        let tint = Rc::new(std::cell::Cell::new(0x336699));
        let seen = reads.clone();
        let color = tint.clone();
        fake.rule(
            3,
            "appearance.fill.color",
            Box::new(move |_| {
                seen.set(seen.get() + 1);
                hex(color.get())
            }),
        );
        let mut scene = Shared(Rc::new(RefCell::new(fake)));
        let mut pipeline = Pipeline::new();
        let view = pipeline::View {
            viewport: LayoutSize::new(240.0, 160.0),
            density: 1.0,
            direction: Direction::Ltr,
        };
        let report = pipeline.layout_phase(&mut scene, &view, None, &mut |_, _| {});
        assert!(!report.overflowed);
        pipeline.draw(&mut scene, &view, 1.0, None);
        assert_eq!(paint_records(&pipeline), children as usize + 2);
        assert_eq!(reads.get(), 1);

        scene.0.borrow_mut().set(2, "existence.visible", Value::Boolean(false));
        tint.set(0x993366);
        let report = pipeline.layout_phase(&mut scene, &view, None, &mut |_, _| {});
        assert!(!report.overflowed);
        crate::engine::draw::take_paint_reads();
        pipeline.draw(&mut scene, &view, 2.0, None);
        let hidden_reads = crate::engine::draw::take_paint_reads();
        assert_eq!(pipeline.painted.iter().map(|p| p.thing).collect::<Vec<_>>(), [1]);
        // BASE retains every hidden child's allocation here. This assertion
        // uses the actual cache, without a newly invented work counter.
        assert_eq!(paint_records(&pipeline), 1, "hidden paint records remain at scale {children}");
        crate::engine::draw::assert_record_byte_bounds();
        crate::runtime::assert_read_buffer_byte_bounds();
        assert_eq!(reads.get(), 1, "a hidden paint expression ran");

        // A cold one-root paint reads exactly the same number of leaves,
        // independently of the dormant subtree's scale.
        let mut one = Fake::default();
        one.add(1, None, &[("geometry.size.width", n(240.0)), ("geometry.size.height", n(160.0))]);
        let mut one = Shared(Rc::new(RefCell::new(one)));
        let mut reference = Pipeline::new();
        reference.layout_phase(&mut one, &view, None, &mut |_, _| {});
        crate::engine::draw::take_paint_reads();
        reference.draw(&mut one, &view, 2.0, None);
        assert_eq!(hidden_reads, crate::engine::draw::take_paint_reads());
        assert_eq!(
            paint_heap_bounds(&pipeline),
            paint_heap_bounds(&reference),
            "dormant payload bytes survive"
        );

        scene.0.borrow_mut().set(2, "existence.visible", Value::Boolean(true));
        let report = pipeline.layout_phase(&mut scene, &view, None, &mut |_, _| {});
        assert!(!report.overflowed);
        assert!(pipeline.draw(&mut scene, &view, 3.0, None).is_some());
        assert_eq!(paint_records(&pipeline), children as usize + 2);
        assert_eq!(reads.get(), 2, "revealing must rebuild from the current source");
    }
}

#[test]
fn dormant_culled_paint_records_follow_the_window_at_three_scales() {
    for rows in [64, 256, 1_024] {
        let fixture = performance_rows(rows, 50.0);
        let fake = fixture.scene.clone();
        {
            let mut scene = fake.borrow_mut();
            scene.set(2, "scroll.virtualization", Value::Boolean(true));
            for id in 3..rows + 3 {
                scene.each(id, 1);
            }
        }
        let mut engine = running(&fake);
        assert_eq!(paint_records(engine.pipeline()), engine.pipeline().painted.len());
        let first: Vec<_> = engine.pipeline().painted.iter().map(|p| p.thing).collect();
        engine.send(wheel_at(3.0, 1, (50.0, 50.0), (0.0, rows as f32 * 25.0), Modifiers::default()));
        let output = tick(&mut engine, 3.5);
        assert!(output.diagnostics.is_empty());
        assert!(engine.pipeline().painted.iter().any(|p| !first.contains(&p.thing)));
        assert_eq!(
            paint_records(engine.pipeline()),
            engine.pipeline().painted.len(),
            "paint allocations accumulate outside the window at scale {rows}",
        );
    }
}

#[test]
fn retained_paint_order_skips_global_setup_and_tracks_edits() {
    use crate::layout::{Direction, Size as LayoutSize};

    let view =
        pipeline::View { viewport: LayoutSize::new(240.0, 160.0), density: 1.0, direction: Direction::Ltr };
    for descendants in [32_u64, 128, 512] {
        let mut fake = Fake::default();
        fake.add(1, None, &[("geometry.size.width", n(240.0)), ("geometry.size.height", n(160.0))]);
        for id in [2, 3] {
            fake.add(
                id,
                Some(1),
                &[
                    ("geometry.size.width", n(20.0)),
                    ("geometry.size.height", n(20.0)),
                    ("appearance.fill.color", hex(0x336699)),
                ],
            );
        }
        fake.add(4, Some(1), &[("existence.visible", Value::Boolean(false))]);
        for id in 5..descendants + 5 {
            fake.add(id, Some(4), &[]);
        }
        let mut scene = Shared(Rc::new(RefCell::new(fake)));
        let mut pipeline = Pipeline::new();
        let step = |pipeline: &mut Pipeline, scene: &mut Shared, expected: &[u64]| {
            let report = pipeline.layout_phase(scene, &view, None, &mut |_, _| {});
            assert!(!report.overflowed);
            crate::engine::draw::take_draw_prepares();
            pipeline.draw(scene, &view, 1.0, None);
            assert_eq!(pipeline.painted.iter().map(|p| p.thing).collect::<Vec<_>>(), expected);
            // Same observer in BASE and candidate: counts the entries
            // actually scanned to prepare this draw, outside layout.
            assert_eq!(crate::engine::draw::take_draw_prepares(), 0, "draw scanned mounted entries");
        };
        step(&mut pipeline, &mut scene, &[1, 2, 3]);
        scene.0.borrow_mut().set(2, "geometry.position.z", n(2.0));
        step(&mut pipeline, &mut scene, &[1, 3, 2]);
        scene.0.borrow_mut().set(3, "geometry.position", sym("fixed"));
        step(&mut pipeline, &mut scene, &[1, 2, 3]);
        scene.0.borrow_mut().insert_before(
            2,
            1_000_000,
            Some(1),
            &[("geometry.size.width", n(10.0)), ("geometry.size.height", n(10.0))],
        );
        step(&mut pipeline, &mut scene, &[1, 1_000_000, 2, 3]);
        scene.0.borrow_mut().remove(2);
        step(&mut pipeline, &mut scene, &[1, 1_000_000, 3]);
        scene.0.borrow_mut().set(3, "geometry.position", sym("relative"));
        scene.0.borrow_mut().set(3, "geometry.position.z", n(-0.0));
        step(&mut pipeline, &mut scene, &[1, 1_000_000, 3]);
        scene.0.borrow_mut().set(1_000_000, "geometry.position.z", n(1.0));
        step(&mut pipeline, &mut scene, &[1, 3, 1_000_000]);
        scene.0.borrow_mut().set(1, "existence.visible", Value::Boolean(false));
        step(&mut pipeline, &mut scene, &[]);
    }
}

#[test]
fn z_order_changes_only_prepare_the_affected_sibling_bucket() {
    use crate::layout::{Direction, Size as LayoutSize};
    let view =
        pipeline::View { viewport: LayoutSize::new(240.0, 160.0), density: 1.0, direction: Direction::Ltr };
    let mut work = Vec::new();
    for descendants in [32_u64, 128, 512] {
        let mut fake = Fake::default();
        for root in [1] {
            fake.add(root, None, &[("geometry.size.width", n(240.0)), ("geometry.size.height", n(160.0))]);
            for child in [root + 1, root + 2] {
                fake.add(
                    child,
                    Some(root),
                    &[
                        ("geometry.size.width", n(20.0)),
                        ("geometry.size.height", n(20.0)),
                        ("appearance.fill.color", hex(0x336699)),
                    ],
                );
            }
        }
        fake.add(4, Some(1), &[("existence.visible", Value::Boolean(false))]);
        for id in 5..descendants + 5 {
            fake.add(id, Some(4), &[]);
        }
        fake.add(1_000_000, None, &[("geometry.size.width", n(240.0)), ("geometry.size.height", n(160.0))]);
        for child in [1_000_001, 1_000_002] {
            fake.add(
                child,
                Some(1_000_000),
                &[
                    ("geometry.size.width", n(20.0)),
                    ("geometry.size.height", n(20.0)),
                    ("appearance.fill.color", hex(0x336699)),
                ],
            );
        }
        let mut scene = Shared(Rc::new(RefCell::new(fake)));
        let mut pipeline = Pipeline::new();
        pipeline.layout_phase(&mut scene, &view, None, &mut |_, _| {});
        pipeline.draw(&mut scene, &view, 1.0, None);
        let mut costs = Vec::new();
        for (target, value, expected) in [
            (2, 2.0, vec![1, 3, 2, 1_000_000, 1_000_001, 1_000_002]),
            (2, 0.0, vec![1, 2, 3, 1_000_000, 1_000_001, 1_000_002]),
            (3, -0.0, vec![1, 2, 3, 1_000_000, 1_000_001, 1_000_002]),
            (4, 1.0, vec![1, 3, 2, 1_000_000, 1_000_001, 1_000_002]),
        ] {
            scene.0.borrow_mut().set(target, "geometry.position.z", n(value));
            pipeline::take_paint_order_work();
            let report = pipeline.layout_phase(&mut scene, &view, None, &mut |_, _| {});
            assert!(!report.overflowed);
            crate::engine::draw::take_draw_prepares();
            pipeline.draw(&mut scene, &view, 2.0, None);
            assert_eq!(pipeline.painted.iter().map(|p| p.thing).collect::<Vec<_>>(), expected);
            // BASE fails on its real two per-draw global setup loops here.
            assert_eq!(crate::engine::draw::take_draw_prepares(), 0, "z edit prepared every mounted entry");
            let cost = pipeline::take_paint_order_work();
            assert_eq!(&cost[..3], &[0, 1, 3], "a z-only edit rebuilt unrelated buckets");
            costs.push(cost);
        }
        for child in [2, 3] {
            scene.0.borrow_mut().set(child, "geometry.position", sym("fixed"));
        }
        pipeline.layout_phase(&mut scene, &view, None, &mut |_, _| {});
        pipeline.draw(&mut scene, &view, 3.0, None);
        scene.0.borrow_mut().set(2, "geometry.position.z", n(-2.0));
        pipeline::take_paint_order_work();
        pipeline.layout_phase(&mut scene, &view, None, &mut |_, _| {});
        crate::engine::draw::take_draw_prepares();
        pipeline.draw(&mut scene, &view, 4.0, None);
        assert_eq!(
            pipeline.painted.iter().map(|p| p.thing).collect::<Vec<_>>(),
            [1, 1_000_000, 1_000_001, 1_000_002, 2, 3]
        );
        assert_eq!(crate::engine::draw::take_draw_prepares(), 0);
        let overlay_cost = pipeline::take_paint_order_work();
        assert_eq!(
            &overlay_cost[..3],
            &[2, 0, 0],
            "overlay z edit touched ordinary roots or sibling buckets"
        );
        costs.push(overlay_cost);
        scene.0.borrow_mut().set(1, "geometry.position.z", n(5.0));
        pipeline::take_paint_order_work();
        pipeline.layout_phase(&mut scene, &view, None, &mut |_, _| {});
        crate::engine::draw::take_draw_prepares();
        pipeline.draw(&mut scene, &view, 5.0, None);
        assert_eq!(
            pipeline.painted.iter().map(|p| p.thing).collect::<Vec<_>>(),
            [1, 1_000_000, 1_000_001, 1_000_002, 2, 3]
        );
        assert_eq!(crate::engine::draw::take_draw_prepares(), 0);
        let root_cost = pipeline::take_paint_order_work();
        assert_eq!(root_cost, [0; 4], "ordinary roots retain native root order");
        costs.push(root_cost);
        work.push(costs);
    }
    assert!(
        work.iter().all(|costs| costs == &work[0]),
        "unrelated descendants increased paint preparation: {work:?}"
    );
}

#[test]
fn focused_virtual_items_keep_real_layout_while_the_camera_moves() {
    for rows in [64, 256, 1_024] {
        let fixture = performance_rows(rows, 30.0);
        let fake = fixture.scene.clone();
        let first_row = fixture.row(0);
        fake.borrow_mut().set(first_row, "interaction.focus.focusable", Value::Boolean(true));
        let mut engine = running(&fake);
        engine.send(key(3.0, 1, "Tab", false));
        tick(&mut engine, 3.5);
        assert_eq!(engine.focused(), Some(first_row));
        engine.send(wheel_at(4.0, 2, (50.0, 50.0), (0.0, rows as f32 * 15.0), Modifiers::default()));
        let output = tick(&mut engine, 4.5);
        assert!(output.diagnostics.is_empty());
        assert_eq!(engine.focused(), Some(first_row));
        let node = engine.pipeline().node_of(first_row).unwrap();
        assert!(
            engine.pipeline().layout().laid_out_last(engine.pipeline().tree(), node),
            "focused row was culled at scale {rows}"
        );
        assert!(
            offset_leaf(&fake)
                .and_then(|value| pipeline::point_of(&value))
                .is_some_and(|offset| offset.y > 0.0),
            "retaining must not reveal the owner or reset the camera"
        );
    }
}

#[test]
fn captured_virtual_items_keep_geometry_until_release() {
    for rows in [64, 256, 1_024] {
        let fixture = performance_rows(rows, 30.0);
        let fake = fixture.scene.clone();
        let first_row = fixture.row(0);
        let first_inner = fixture.inner(0);
        let mut engine = running(&fake);
        engine.send(press(3.0, 1, PointerPhase::Down, 5.0, 5.0));
        tick(&mut engine, 3.5);
        assert_eq!(engine.input.capture_target(), Some(first_inner));
        engine.send(wheel_at(4.0, 2, (50.0, 50.0), (0.0, rows as f32 * 15.0), Modifiers::default()));
        let output = tick(&mut engine, 4.5);
        assert!(output.diagnostics.is_empty());
        assert_eq!(engine.input.capture_target(), Some(first_inner));
        for thing in [first_row, first_inner] {
            let node = engine.pipeline().node_of(thing).unwrap();
            assert!(
                engine.pipeline().layout().laid_out_last(engine.pipeline().tree(), node),
                "capture owner/ancestor was culled at scale {rows}: {thing}"
            );
        }
        engine.send(press(5.0, 3, PointerPhase::Up, 5.0, 5.0));
        tick(&mut engine, 5.5);
        assert_eq!(engine.input.capture_target(), None);
        let node = engine.pipeline().node_of(first_row).unwrap();
        assert!(engine.pipeline().layout().node(node).unwrap().culled, "released geometry remained pinned");
    }
}

#[test]
fn active_text_selection_keeps_its_offscreen_layout_and_range() {
    for rows in [64, 256, 1_024] {
        let fixture = performance_rows(rows, 30.0);
        let fake = fixture.scene.clone();
        let first_inner = fixture.inner(0);
        {
            let mut scene = fake.borrow_mut();
            scene.set(first_inner, "input.type", sym("line"));
            scene.set(first_inner, "input.value", text("alpha beta"));
            scene.set(first_inner, "geometry.size.width", n(140.0));
            scene.set(first_inner, "interaction.focus.focusable", Value::Boolean(true));
        }
        let mut engine = running(&fake);
        engine.send(key(3.0, 1, "Tab", false));
        tick(&mut engine, 3.5);
        assert_eq!(engine.focused(), Some(first_inner));
        engine.send(text_event(4.0, 2, TextEvent::Select { range: TextRange { start: 1, end: 4 } }));
        tick(&mut engine, 4.5);
        engine.send(wheel_at(5.0, 3, (50.0, 50.0), (0.0, rows as f32 * 15.0), Modifiers::default()));
        let output = tick(&mut engine, 5.5);
        assert!(output.diagnostics.is_empty());
        let editing = engine.input.editing(engine.pipeline(), 5.5, None).expect("active input");
        assert_eq!(editing.selection, (1, 4));
        let node = engine.pipeline().node_of(first_inner).unwrap();
        assert!(
            engine.pipeline().layout().laid_out_last(engine.pipeline().tree(), node),
            "active text selection lost its geometry at scale {rows}"
        );
    }
}

#[path = "metrics/motion.rs"]
mod motion;

mod oracle_evict_tests;
