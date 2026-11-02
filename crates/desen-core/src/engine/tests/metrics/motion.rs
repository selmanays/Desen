//! Actual authored motion inside automatic culling, with source/state oracles.
//! This child uses the existing A6 native Work and owner byte subtotals.
use super::*;

fn design(scale: usize) -> Vec<(String, String)> {
    vec![
        ("types.dsn".into(), "type Item key id\n  id: text\n".into()),
        (
            "screens/home.dsn".into(),
            format!(
                r#"thing home
  geometry.size.width: 240
  geometry.size.height: 160
  layout.flow: vertical
  state.local: {{ $run = false, $shown = true, $edges = 0, $items: list<Item> = map(range({scale}), $i -> {{ id: "i{{$i}}" }}) }}
  interaction.keyboard.key("g"): set $run = true
  interaction.keyboard.key("s"): set $run = false
  interaction.keyboard.key("h"): set $shown = false
  logic.when($run, changes): increment $edges

  thing rows
    geometry.size.width: 240
    geometry.size.height: 120
    existence.visible: $shown
    layout.flow: vertical
    scroll.scrollable: true

    thing row
      structure.each: $items as $item
      state.local: {{ $mountUid: text = uid(), $kept = 0 }}
      geometry.size.width: 120
      geometry.size.height: 20
      appearance.fill.color: #336699
      motion.animation.play: $run
      motion.animation.from: {{ appearance.fill.color: #000000 }}
      motion.animation.to: {{ appearance.fill.color: #FFFFFF }}
      motion.animation.duration: 1000ms
      motion.animation.easing: linear

  thing hidden
    existence.visible: false

    thing row
      structure.each: $items as $item
      state.local: {{ $mountUid: text = uid(), $kept = 0 }}
      geometry.size.width: 120
      geometry.size.height: 20
      appearance.fill.color: #336699
      motion.animation.play: $run
      motion.animation.from: {{ appearance.fill.color: #000000 }}
      motion.animation.to: {{ appearance.fill.color: #FFFFFF }}
      motion.animation.duration: 1000ms
      motion.animation.easing: linear
"#
            ),
        ),
    ]
}

fn step<const N: usize>(
    engines: &mut [Engine; N],
    message: Message,
    modes: [OracleMode; N],
    times: &mut Vec<f64>,
) -> (Reply, Work) {
    let mut replies = Vec::new();
    let mut observations = Vec::new();
    let mut native = Work::default();
    for (index, (engine, mode)) in engines.iter_mut().zip(modes).enumerate() {
        mode.before_message(engine, &message);
        take_work();
        let began = std::time::Instant::now();
        let reply = engine.send(message.clone());
        let elapsed = ms(began);
        let work = take_work();
        mode.after_message(engine);
        if index == 0 {
            native = work;
            if matches!(&message.body, MessageBody::Tick) {
                times.push(elapsed);
            }
        }
        if let Reply::Tick(output) = &reply {
            assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        }
        replies.push(reply);
        observations.push(engine.oracle_observation());
    }
    for index in 1..N {
        assert_eq!(
            observations[0], observations[index],
            "source, mount, uid, state or watcher drift at {message:?}"
        );
        assert_eq!(
            replies[0], replies[index],
            "exact Frame/semantics/request/input/schedule/diagnostic drift at {message:?}"
        );
    }
    (replies.remove(0), native)
}
fn marker_color(reply: &Reply) -> Rgba8 {
    let Reply::Tick(output) = reply else { panic!("tick output") };
    let colors: Vec<_> = frame_parts(output)
        .into_iter()
        .filter_map(|part| match part {
            PartKind::Rect(rect) => match rect.fill {
                Some(FramePaint::Solid(color)) => Some(color),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let color = *colors.first().expect("an actually painted moving row");
    assert!(colors.iter().all(|found| *found == color), "visible identical rows diverged");
    color
}

#[test]
fn authored_motion_culling_has_scale_independent_active_work_and_quiet_stop() {
    // held() counts the whole thread, including every reference engine's
    // deliberate per-owner cache retirement scratch. Audit native retained
    // growth in the real Normal engine first, using the identical trace.
    let native_payload_deltas = motion_trace([OracleMode::Normal]);
    assert!(
        native_payload_deltas.iter().all(|bytes| *bytes <= native_payload_deltas[0]),
        "motion materialization grew with dormant rows: {native_payload_deltas:?}"
    );
    // The full reference trace keeps every semantic/output/owner/work guard,
    // including per-active-Tick non-growth of the three-engine total.
    motion_trace([OracleMode::Normal, OracleMode::EagerLayout, OracleMode::UncachedMeasurementsAndPaint]);
}

fn motion_trace<const N: usize>(modes: [OracleMode; N]) -> Vec<isize> {
    let mut costs = Vec::new();
    let mut payload_deltas = Vec::new();
    for scale in [32, 128, 512] {
        let files = design(scale);
        let mut engines = modes.map(OracleMode::engine);
        // The allocator observes engine payload, not growth of this
        // test's own timing/work buffers. Reserve the actual message trace.
        let timed_ticks = [
            4.0, 20.0, 120.0, 220.0, 320.0, 420.0, 520.0, 620.0, 720.0, 820.0, 920.0, 1020.0, 1030.0, 1050.0,
            1070.0, 1090.0, 1100.0,
        ];
        let active_times = [320.0, 420.0, 520.0, 620.0, 720.0, 820.0, 920.0];
        let mut times = Vec::with_capacity(timed_ticks.len());
        let mut active = Vec::with_capacity(active_times.len());
        let (loaded, _) = step(
            &mut engines,
            Message {
                t: 1.0,
                body: MessageBody::Load(Load { archive: archive(&files), hash: None, bindings: None }),
            },
            modes,
            &mut times,
        );
        let Reply::Load(loaded) = loaded else { panic!("load output") };
        assert!(loaded.ok && loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        step(&mut engines, launch(2.0, 240.0, 160.0), modes, &mut times);
        step(&mut engines, Message { t: 4.0, body: MessageBody::Tick }, modes, &mut times);
        let mount = engines[0].program.oracle_observation().unwrap().mount_seq;
        let edge = engines[0].state(HOME, "edges").unwrap();
        let loaded_payload = desen_counting_allocator::held();
        step(&mut engines, key(10.0, 1, "g", false), modes, &mut times);
        step(&mut engines, Message { t: 20.0, body: MessageBody::Tick }, modes, &mut times);
        step(&mut engines, Message { t: 120.0, body: MessageBody::Tick }, modes, &mut times);
        step(&mut engines, Message { t: 220.0, body: MessageBody::Tick }, modes, &mut times);
        let warm_payload = desen_counting_allocator::held();
        let warm_layout = layout_heap_bounds(&engines[0]);
        let warm_pipeline = pipeline_heap_bounds(&engines[0]);
        let warm_paint = paint_heap_bounds(engines[0].pipeline());

        for time in active_times {
            let (reply, work) =
                step(&mut engines, Message { t: time, body: MessageBody::Tick }, modes, &mut times);
            // Authentic no-motion BASE must fail this real output assertion;
            // source setup, new symbols or a scheduling flag cannot pass it.
            let channel = (((time - 20.0) / 1000.0) * 255.0_f64).round() as u8;
            assert_eq!(
                marker_color(&reply),
                Rgba8::new(channel, channel, channel, 255),
                "visible row did not actually animate at scale{scale}"
            );
            let Reply::Tick(output) = reply else { unreachable!() };
            assert!(output.schedule.vsync);
            drop(output);
            assert!(
                desen_counting_allocator::held() <= warm_payload,
                "unchanged hidden/culled rows grew native retained payload at scale{scale}"
            );
            assert_eq!(layout_heap_bounds(&engines[0]), warm_layout);
            assert_eq!(pipeline_heap_bounds(&engines[0]), warm_pipeline);
            assert_eq!(paint_heap_bounds(engines[0].pipeline()), warm_paint);
            active.push(work);
        }
        assert!(
            active.windows(2).all(|pair| pair[0] == pair[1]),
            "active work drifted without a source or viewport change: {active:?}"
        );
        costs.push(active);
        payload_deltas.push(warm_payload - loaded_payload);
        step(&mut engines, Message { t: 1020.0, body: MessageBody::Tick }, modes, &mut times);
        let (reply, _) =
            step(&mut engines, Message { t: 1030.0, body: MessageBody::Tick }, modes, &mut times);
        let Reply::Tick(output) = reply else { unreachable!() };
        assert!(
            output.frame.is_none() && !output.schedule.vsync && output.schedule.due.is_none(),
            "finished motion did not become quiet"
        );
        drop(output);
        step(&mut engines, key(1040.0, 2, "s", false), modes, &mut times);
        step(&mut engines, Message { t: 1050.0, body: MessageBody::Tick }, modes, &mut times);
        step(&mut engines, key(1060.0, 3, "g", false), modes, &mut times);
        step(&mut engines, Message { t: 1070.0, body: MessageBody::Tick }, modes, &mut times);
        step(&mut engines, key(1080.0, 4, "h", false), modes, &mut times);
        step(&mut engines, Message { t: 1090.0, body: MessageBody::Tick }, modes, &mut times);
        let (reply, quiet) =
            step(&mut engines, Message { t: 1100.0, body: MessageBody::Tick }, modes, &mut times);
        let Reply::Tick(output) = reply else { unreachable!() };
        assert!(
            output.frame.is_none() && !output.schedule.vsync && output.schedule.due.is_none(),
            "hidden clock kept requesting frames"
        );
        assert_eq!(quiet, Work::default());
        assert_eq!(
            engines[0].program.oracle_observation().unwrap().mount_seq,
            mount,
            "hiding/culling changed real mount lifetime"
        );
        let Value::Number(edge) = edge else { panic!("edge source") };
        assert_eq!(
            engines[0].state(HOME, "edges"),
            Some(n(edge + 3.0)),
            "real source watcher edges survive output culling"
        );
        assert_eq!(times.len(), timed_ticks.len(), "the planned actual tick trace was completely observed");
        eprintln!(
            "authored-motion modes{N} scale{scale}: {}ms; active {:?}; thread payload delta{}; layout{:?}; pipeline{:?}; paint{:?}",
            spread(times),
            costs.last().unwrap(),
            payload_deltas.last().unwrap(),
            warm_layout,
            warm_pipeline,
            warm_paint
        );
    }
    assert!(
        costs.iter().all(|cost| cost == &costs[0]),
        "unchanged hidden/culled rows caused global work: {costs:?}"
    );
    payload_deltas
}
