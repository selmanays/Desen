//! Layout time stays polynomial in tree depth: things nested MAX_DEPTH
//! (THING_DEPTH) deep lay out well within a bound that work doubling with
//! every level misses by many orders of magnitude.

use super::*;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Each tree here lays out in about a millisecond in the dev profile.
const BOUND: Duration = Duration::from_secs(1);

/// Builds and checks a scene in its owning worker. Only the real compute
/// call is timed; the Scene and its single-thread allocation ledger never
/// cross a thread boundary. The 1 MiB stack and strict per-layout bound stay.
#[track_caller]
fn lay_out_in_time(run: impl FnOnce(&mut dyn FnMut(&mut Scene)) + Send + 'static) {
    let (ready, prepared) = mpsc::channel();
    let (start, begin) = mpsc::channel();
    let (done, result) = mpsc::channel();
    let worker = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            run(&mut |scene: &mut Scene| {
                ready.send(()).unwrap();
                begin.recv().unwrap();
                scene.layout.compute(&scene.tree, &scene.env, &mut scene.text);
                done.send(()).unwrap();
            });
        })
        .unwrap();
    // Fixture construction was outside the timed call before this change.
    // Wait until that same construction is complete before starting BOUND.
    if prepared.recv().is_err() {
        if let Err(error) = worker.join() {
            std::panic::resume_unwind(error);
        }
        panic!("the fixture did not request a layout");
    }
    let began = Instant::now();
    start.send(()).unwrap();
    match result.recv_timeout(BOUND.saturating_sub(began.elapsed())) {
        Ok(()) => {}
        Err(RecvTimeoutError::Timeout) => panic!("layout took longer than {BOUND:?}"),
        Err(RecvTimeoutError::Disconnected) => {
            if let Err(error) = worker.join() {
                std::panic::resume_unwind(error);
            }
            panic!("layout panicked");
        }
    }
    // Result delivery ends the layout timeout. Every original geometry
    // assertion then runs on the same owned Scene, and its panic is retained.
    if let Err(error) = worker.join() {
        std::panic::resume_unwind(error);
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
/// the next level first, then an "a" text styled by `text` whose top padding
/// varies, so the texts' baselines sit at different heights in their boxes.
fn nested(level: impl Fn(u32) -> Style, text: &Style) -> (Scene, Vec<Text>) {
    let mut scene = Scene::new(4000.0, 800.0);
    let mut levels = vec![scene.root(level(0))];
    for depth in 1..MAX_DEPTH {
        let parent = levels[levels.len() - 1];
        levels.push(scene.add(parent, level(depth)));
    }
    let mut texts = Vec::new();
    for (depth, &parent) in (0u32..).zip(&levels) {
        let top = f64::from(depth % 5) * 3.0;
        let style = Style { padding: Padding { top, ..Padding::all(0.0) }, ..text.clone() };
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
        lay_out_in_time(move |layout| {
            let (mut scene, texts) = nested(|_| baseline_row(flow.clone()), &Style::DEFAULT);
            layout(&mut scene);
            assert_row_texts_line_up(&scene, &texts);
        });
    }
}

/// L5 steps 2–4: a level with a `%` basis that grows beside a growing text
/// is measured at its fit width and at the width its row gives it, which
/// differ at every level, so each level is measured under one more input
/// than its parent.
#[test]
fn nested_growing_rows_with_percent_bases_lay_out_in_time() {
    lay_out_in_time(|layout| {
        let row =
            Style { flow: Flow::Horizontal, grow: 1.0, basis: Some(Length::percent(50.0)), ..Style::DEFAULT };
        let (mut scene, texts) = nested(|_| row.clone(), &Style { grow: 1.0, ..Style::DEFAULT });
        layout(&mut scene);
        // The root fits every text. Each level's row gives the nested level half
        // its width and the text 8 px, then shares what is left between them;
        // once nothing is left neither can shrink (L6) and the text overflows.
        let mut width = f64::from(MAX_DEPTH) * CHAR;
        for text in &texts[..texts.len() - 1] {
            let free = width / 2.0 - CHAR;
            width = if free > 0.0 { width / 2.0 + free / 2.0 } else { width / 2.0 };
            assert_close(scene.viewport(text.id).x, width);
        }
        assert_close(scene.viewport(texts[texts.len() - 1].id).x, 0.0);
    });
}

#[test]
fn nested_rows_and_columns_with_baseline_alignment_lay_out_in_time() {
    lay_out_in_time(|layout| {
        let (mut scene, texts) = nested(
            |depth| baseline_row(if depth % 2 == 0 { Flow::Horizontal } else { Flow::Vertical }),
            &Style::DEFAULT,
        );
        layout(&mut scene);
        assert_row_texts_line_up(&scene, &texts);
    });
}

#[test]
fn nested_levels_of_every_flow_and_alignment_lay_out_in_time() {
    let flows = [
        Flow::Horizontal,
        Flow::Vertical,
        Flow::Wrap { line_gap: None, line_alignment: LineAlignment::Center },
        Flow::Grid { columns: vec![Track::Fit, Track::Fr(1.0)], rows: vec![], row_gap: None },
        Flow::Overlay,
        Flow::Free,
    ];
    let alignments =
        [Alignment::Start, Alignment::Center, Alignment::End, Alignment::Stretch, Alignment::Baseline];
    for flow in &flows {
        for align_children in alignments {
            let flow = flow.clone();
            lay_out_in_time(move |layout| {
                let level = Style { flow: flow.clone(), align_children, ..Style::DEFAULT };
                let (mut scene, texts) = nested(|_| level.clone(), &Style::DEFAULT);
                layout(&mut scene);
                let deepest = texts[texts.len() - 1].id;
                assert!(scene.layout.node(deepest).is_some_and(|n| n.seen), "{flow:?}, {align_children:?}");
            });
        }
    }
}

/// L5 steps 2–3: a level whose main size is 50 % grows beside a growing text
/// and a 40 px thing. Its basis, half the level above, is known without
/// measuring, and it is laid out at the size it grows to, three quarters of
/// the level above less half the text and the 40 px. Were it measured at its
/// basis as well, every level would be laid out at twice as many sizes as the
/// level above.
#[test]
fn nested_growing_percent_rows_and_columns_lay_out_in_time() {
    for main in [Axis::X, Axis::Y] {
        lay_out_in_time(move |layout| {
            let along = |main_size, cross_size| match main {
                Axis::X => sized(main_size, cross_size),
                Axis::Y => sized(cross_size, main_size),
            };
            let flow = if main == Axis::X { Flow::Horizontal } else { Flow::Vertical };
            let level = Style { flow, grow: 1.0, ..along(pct(50.0), SizeValue::Fit) };
            let mut scene = Scene::new(1e7, 1e7);
            let mut levels = vec![scene.root(level.clone())];
            loop {
                let parent = levels[levels.len() - 1];
                scene.text(parent, Style { grow: 1.0, ..Style::DEFAULT }, "x yz");
                if levels.len() == MAX_DEPTH as usize {
                    break;
                }
                scene.add(parent, along(px(40.0), px(10.0)));
                levels.push(scene.add(parent, level.clone()));
            }
            layout(&mut scene);
            // The text is 4 characters wide and one line tall.
            let fixed = 40.0 + if main == Axis::X { 4.0 * CHAR } else { LINE };
            let mut size = 0.5e7;
            for &level in &levels {
                assert_close(scene.frame(level).size().get(main), size);
                // Once nothing is left to grow, the next level keeps its basis.
                let free = size / 2.0 - fixed;
                size = if free > 0.0 { size / 2.0 + free / 2.0 } else { size / 2.0 };
            }
        });
    }
}

/// L5 steps 1–3, L7: a clipping wrap's fit width is the width its row
/// offers, so the row measures the wrap there for its basis, then shrinks it
/// to four fifths of that beside a 20 % sibling, and the next row fills the
/// wrap's content box. The row reads only the width at the basis: were the
/// wrap's height solved there too, every row would be laid out at twice as
/// many widths as the row above.
#[test]
fn nested_shrinking_wraps_lay_out_in_time() {
    lay_out_in_time(|layout| {
        let row = Style { flow: Flow::Horizontal, ..Style::DEFAULT };
        let wrap = Style {
            flow: Flow::Wrap { line_gap: None, line_alignment: LineAlignment::Start },
            clipping: true,
            padding: Padding::all(1.0),
            ..Style::DEFAULT
        };
        let mut scene = Scene::new(1e7, 800.0);
        let mut rows = vec![scene.root(Style { width: SizeValue::Fill, ..row.clone() })];
        let mut wraps = Vec::new();
        while rows.len() < MAX_DEPTH as usize / 2 {
            let parent = rows[rows.len() - 1];
            let wrap = scene.add(parent, wrap.clone());
            scene.add(parent, sized(pct(20.0), px(10.0)));
            wraps.push(wrap);
            rows.push(scene.add(wrap, row.clone()));
        }
        // Wider than the viewport, so every wrap's single line is too.
        let leaf = Style { content: Content::Fixed { width: 2e7, height: 10.0 }, ..Style::DEFAULT };
        scene.add(rows[rows.len() - 1], leaf);
        layout(&mut scene);
        let mut width = 1e7;
        for (index, &row) in rows.iter().enumerate() {
            assert_close(scene.frame(row).width, width);
            if let Some(&wrap) = wraps.get(index) {
                assert_close(scene.frame(wrap).width, 0.8 * width);
            }
            width = (0.8 * width - 2.0).max(0.0);
        }
    });
}
