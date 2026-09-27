//! Layout time stays polynomial in tree depth: things nested MAX_DEPTH
//! (THING_DEPTH) deep lay out well within a bound that work doubling with
//! every level misses by many orders of magnitude.

use super::*;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// Each tree here lays out in about a millisecond in the dev profile.
const BOUND: Duration = Duration::from_secs(1);

/// Lays `scene` out once on a 1 MiB stack, like WebAssembly's, failing when
/// that takes longer than `BOUND`.
#[track_caller]
fn lay_out_in_time(mut scene: Scene) -> Scene {
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            scene.layout.compute(&scene.tree, &scene.env, &mut scene.text);
            let _ = sender.send(scene);
        })
        .unwrap();
    match receiver.recv_timeout(BOUND) {
        Ok(scene) => scene,
        Err(RecvTimeoutError::Timeout) => panic!("layout took longer than {BOUND:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("layout panicked"),
    }
}

/// A text of a nested level: its id, its top padding, and whether its
/// parent is a row (a horizontal or wrap flow).
struct Text {
    id: NodeId,
    top: f64,
    in_row: bool,
}

/// Levels nested MAX_DEPTH deep, level `d` styled by `level(d)`: each holds
/// the next level first, then a text whose top padding varies, so the texts'
/// baselines sit at different heights in their boxes.
fn nested(level: impl Fn(u32) -> Style) -> (Scene, Vec<Text>) {
    let mut scene = Scene::new(4000.0, 800.0);
    let mut levels = vec![scene.root(level(0))];
    for depth in 1..MAX_DEPTH {
        let parent = levels[levels.len() - 1];
        levels.push(scene.add(parent, level(depth)));
    }
    let mut texts = Vec::new();
    for (depth, &parent) in (0u32..).zip(&levels) {
        let top = f64::from(depth % 5) * 3.0;
        let style = Style { padding: Padding { top, ..Padding::all(0.0) }, ..Style::DEFAULT };
        let id = scene.text(parent, style, "a");
        let in_row = !matches!(level(depth).flow, Flow::Vertical);
        texts.push(Text { id, top, in_row });
    }
    (scene, texts)
}

fn baseline_row(flow: Flow) -> Style {
    Style { flow, align_children: Alignment::Baseline, ..Style::DEFAULT }
}

/// L5 step 6, L12: a row aligns its text's baseline with the nested level's
/// first baseline, which is that of the level's first child, and so on down
/// to the deepest text, so every text in a row shares one baseline.
#[track_caller]
fn assert_row_texts_line_up(scene: &Scene, texts: &[Text]) {
    let baseline = |t: &Text| scene.viewport(t.id).y + t.top + BASELINE;
    let deepest = texts.last().map(baseline).unwrap();
    for text in texts.iter().filter(|t| t.in_row) {
        assert_close(baseline(text), deepest);
    }
}

#[test]
fn nested_baseline_rows_lay_out_in_time() {
    let wrap = Flow::Wrap { line_gap: None, line_alignment: LineAlignment::Start };
    for flow in [Flow::Horizontal, wrap] {
        let (scene, texts) = nested(|_| baseline_row(flow.clone()));
        let scene = lay_out_in_time(scene);
        assert_row_texts_line_up(&scene, &texts);
    }
}

#[test]
fn nested_rows_and_columns_with_baseline_alignment_lay_out_in_time() {
    let (scene, texts) =
        nested(|depth| baseline_row(if depth % 2 == 0 { Flow::Horizontal } else { Flow::Vertical }));
    let scene = lay_out_in_time(scene);
    assert_row_texts_line_up(&scene, &texts);
}
