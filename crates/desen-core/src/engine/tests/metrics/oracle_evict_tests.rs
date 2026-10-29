//! Real existing EvictAll hook: warm text cache must actually be discarded.
use super::*;
#[test]
fn eviction_mode_discards_real_shaping_memos_without_resetting_semantic_state() {
    let mut engine = OracleMode::UncachedMeasurementsAndPaint.engine();
    let files=vec![("screens/home.dsn".into(),"thing home\n  geometry.size: 200\n  state.local: { $kept = 7, $uid: text = uid() }\n  state.derived: { $caption = \"value {$kept}\" }\n\n  thing label\n    content.text.value: $caption\n    content.text.fill: #123456\n".into())];
    let load_message = Message {
        t: 1.0,
        body: MessageBody::Load(Load { archive: archive(&files), hash: None, bindings: None }),
    };
    let mut reference = OracleMode::Normal.engine();
    let Reply::Load(reference_load) = reference.send(load_message.clone()) else { panic!("reference load") };
    assert!(reference_load.ok && reference_load.diagnostics.is_empty(), "{:?}", reference_load.diagnostics);
    reference.send(launch(2.0, 200.0, 200.0));
    let reference_warm = tick(&mut reference, 3.0);
    assert!(reference_warm.diagnostics.is_empty());
    let Reply::Load(load) = engine.send(load_message) else { panic!("real load") };
    assert!(load.ok && load.diagnostics.is_empty(), "{:?}", load.diagnostics);
    engine.send(launch(2.0, 200.0, 200.0));
    let warm = tick(&mut engine, 3.0);
    assert!(warm.diagnostics.is_empty(), "{:?}", warm.diagnostics);
    assert!(frame_parts(&warm).iter().any(|p| matches!(p, PartKind::Text(_))), "actual shaped glyph frame");
    let thing = engine.find("screens/home.dsn#home/label").expect("actual mounted text");
    let node = engine.pipeline.node_of(thing).unwrap();
    assert!(
        engine.pipeline.measurer.as_ref().unwrap().is_shaped(node),
        "the native cache must really be warm"
    );
    let fonts = engine.pipeline.measurer.as_ref().unwrap().fonts() as *const _ as usize;
    let before = engine.program.oracle_observation().unwrap();
    OracleMode::UncachedMeasurementsAndPaint
        .before_message(&mut engine, &Message { t: 19.0, body: MessageBody::Tick });
    assert!(
        !engine.pipeline.measurer.as_ref().unwrap().is_shaped(node),
        "the every-frame eviction mode still retained an actual paragraph cache"
    );
    assert_eq!(
        engine.pipeline.measurer.as_ref().unwrap().fonts() as *const _ as usize,
        fonts,
        "font/glyph authority is not a cache reset"
    );
    assert_eq!(
        engine.program.oracle_observation().unwrap(),
        before,
        "eviction must not reset cells, mount/task/clock identity or effects"
    );
    let after = tick(&mut engine, 19.0);
    assert!(after.diagnostics.is_empty(), "{:?}", after.diagnostics);
    let reference_after = tick(&mut reference, 19.0);
    assert_eq!(
        after, reference_after,
        "rebuilding caches cannot manufacture output, requests, semantics or schedule"
    );
    assert_eq!(
        engine.program.oracle_observation().unwrap(),
        reference.program.oracle_observation().unwrap(),
        "a recompute cannot manufacture semantic events"
    );
}
