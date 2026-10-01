//! Offered value choices come from a quick type and structure check, not a
//! search for a completion (08 §8.6 item 4), so a choice can leave a draft
//! that no further choice finishes: a dead end. Random walks over typed
//! lines count them. Every value a walk finishes must be globally valid.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use desen_core::editor::{Editor, InputKind, LineRef, Page, Pick, Query, ThingRef, ValueDraft};
use desen_core::syntax::parse_package;

/// SplitMix64, as the engine's `uid()` (07 §14 item 5).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn editor() -> Editor {
    let files = [
        (
            "package.dsn".to_string(),
            b"desen 1\n\npackage acme/dead-ends\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        (
            "pages/home.dsn".to_string(),
            b"page home\n\nthing home\n  state.local: { $count: number = 0, $title: text = \"hello\", $shown = true, $optional: boolean? }\n\n  thing target\n    state.local: { $own = true }\n    structure.each: [true, false]\n\n  thing other\n    state.local: { $alien = false }\n".to_vec(),
        ),
    ];
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let editor = Editor::new(&package.unwrap());
    assert!(editor.errors().is_empty(), "{:#?}", editor.errors());
    editor
}

fn target() -> ThingRef {
    ThingRef { page: Page::new("home"), path: vec!["home".into(), "target".into()] }
}

/// What a walk types into a free input.
fn text_for(kind: InputKind) -> &'static str {
    match kind {
        InputKind::Number => "1",
        InputKind::Length => "10",
        InputKind::Duration => "100ms",
        InputKind::Angle => "90deg",
        InputKind::Color => "#FF0000",
        InputKind::Fraction => "1fr",
        InputKind::Path => "existence.visible",
        InputKind::Text => "a",
        InputKind::Name => "x1",
    }
}

#[derive(Default)]
struct Outcome {
    finished: usize,
    dead_ends: usize,
    too_long: usize,
    rejected_inputs: usize,
    /// Offered choices that choosing refused: a bug, never expected.
    rejected_picks: usize,
    /// Dead ends by the labels that led to them, to see what produces them.
    trails: Vec<String>,
    /// How many option questions were asked, and how long they took.
    questions: usize,
    asking: Duration,
    slowest: Duration,
}

const LINES: [&str; 12] = [
    "existence.visible",
    "scroll.offset",
    "geometry.size.width",
    "geometry.size.height",
    "content.text.value",
    "existence.opacity",
    "content.text.fill",
    "layout.flow",
    "layout.distribution.gap",
    "structure.each",
    "motion.transition.properties",
    "state.local",
];

const WALKS: usize = 100;

/// What the quick check leaves unsaid, measured on 100 walks per line (see
/// docs/decisions/quick-option-check.md). A line not listed may have at most
/// a quarter of its walks end in a dead end.
const DEAD_END_CAPS: [(&str, usize); 2] = [("structure.each", 60), ("scroll.offset", 40)];

const DEPTH: usize = 24;

/// A walk finishes more often than it grows: forms and member steps open
/// more holes, so they weigh less than the choices that fill one.
fn weight(pick: &Pick) -> usize {
    match pick {
        Pick::Form(_) | Pick::Read(_) | Pick::Call(_) => 1,
        Pick::Finish => 6,
        _ => 3,
    }
}

fn walk(base: &Editor, key: &str, first: &ValueDraft, rng: &mut Rng, total: &mut Outcome) {
    let mut draft = first.clone();
    let mut trail: Vec<String> = Vec::new();
    for _ in 0..DEPTH {
        if draft.is_complete() {
            let command = base.finish_value(&draft).unwrap_or_else(|rejection| {
                panic!("{key}: a complete draft cannot finish: {rejection:?} after {trail:?}")
            });
            let after = base
                .apply(&command)
                .unwrap_or_else(|rejection| panic!("{key}: {command:?} is refused: {rejection:?}"));
            assert!(after.errors().is_empty(), "{key}: {command:?} adds errors: {:?}", after.errors());
            total.finished += 1;
            return;
        }
        let asked = Instant::now();
        let options = base.options(&Query::ValuePart(draft.clone()));
        let took = asked.elapsed();
        total.questions += 1;
        total.asking += took;
        total.slowest = total.slowest.max(took);
        if options.is_empty() {
            total.dead_ends += 1;
            total.trails.push(trail.join(" > "));
            return;
        }
        let sum: usize = options.iter().map(|choice| weight(&choice.pick)).sum();
        let mut roll = rng.below(sum);
        let choice = options
            .iter()
            .find(|choice| match roll.checked_sub(weight(&choice.pick)) {
                Some(rest) => {
                    roll = rest;
                    false
                }
                None => true,
            })
            .unwrap_or(&options[0]);
        let input = matches!(choice.pick, Pick::Input(_));
        let next = match &choice.pick {
            Pick::Input(input) => base.complete_value_input(&draft, input, text_for(input.kind)),
            pick => base.choose_value(&draft, pick),
        };
        match next {
            Ok(next) => {
                trail.push(choice.label.clone());
                draft = next;
            }
            // A typed sample may not fit the line; an offered pick must apply.
            Err(_) if input => total.rejected_inputs += 1,
            Err(_) => total.rejected_picks += 1,
        }
    }
    total.too_long += 1;
}

#[test]
fn random_walks_finish_globally_valid_values_and_count_their_dead_ends() {
    let base = editor();
    let mut all = Outcome::default();
    let mut lines = 0;
    for (index, key) in LINES.iter().enumerate() {
        let line = LineRef::new(&target(), key);
        let Ok(first) = base.begin_value(&line) else { continue };
        lines += 1;
        let mut rng = Rng(0xD0_0000 + index as u64);
        let mut line_total = Outcome::default();
        for _ in 0..WALKS {
            walk(&base, key, &first, &mut rng, &mut line_total);
        }
        eprintln!(
            "{key:32} finished {:3} dead ends {:3} too long {:3} rejected inputs {:3}; {} questions, mean {:.2} ms, slowest {:.1} ms",
            line_total.finished,
            line_total.dead_ends,
            line_total.too_long,
            line_total.rejected_inputs,
            line_total.questions,
            line_total.asking.as_secs_f64() * 1000.0 / line_total.questions.max(1) as f64,
            line_total.slowest.as_secs_f64() * 1000.0
        );
        for trail in line_total.trails.iter().take(60) {
            eprintln!("    dead end: {key}: {trail}");
        }
        all.trails.extend(line_total.trails.iter().map(|t| format!("{key}: {t}")));
        all.questions += line_total.questions;
        all.asking += line_total.asking;
        all.slowest = all.slowest.max(line_total.slowest);
        all.finished += line_total.finished;
        all.dead_ends += line_total.dead_ends;
        all.too_long += line_total.too_long;
        all.rejected_inputs += line_total.rejected_inputs;
        all.rejected_picks += line_total.rejected_picks;
        // The dead ends of one kind of line are counted, and may not grow.
        let cap = DEAD_END_CAPS.iter().find(|(line, _)| line == key).map_or(WALKS / 4, |(_, cap)| *cap);
        assert!(line_total.dead_ends <= cap, "{key}: {} dead ends, over {cap}", line_total.dead_ends);
    }
    let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
    for trail in &all.trails {
        let last = trail.rsplit(" > ").next().unwrap_or("");
        let kind = if last == "<call>" {
            "call form with no function"
        } else if last.starts_with("<@") || last.starts_with("<self") || last.starts_with("<parent") {
            "member path"
        } else if last == "finish" {
            "finish"
        } else {
            "other"
        };
        *kinds.entry(format!("{kind}: {last}")).or_default() += 1;
    }
    for (kind, count) in &kinds {
        eprintln!("  by last step x{count}: {kind}");
    }
    let walks = lines * WALKS;
    eprintln!(
        "dead ends: {} of {walks} walks over {lines} lines; finished {}, too long {}, rejected inputs {}; {} questions, mean {:.2} ms, slowest {:.1} ms",
        all.dead_ends,
        all.finished,
        all.too_long,
        all.rejected_inputs,
        all.questions,
        all.asking.as_secs_f64() * 1000.0 / all.questions.max(1) as f64,
        all.slowest.as_secs_f64() * 1000.0
    );
    assert_eq!(lines, LINES.len(), "every line must be able to start a draft");
    assert_eq!(all.rejected_picks, 0, "an offered choice was refused");
    assert!(all.finished >= walks * 2 / 5, "walks rarely finish: {} of {walks}", all.finished);
    assert!(all.dead_ends <= walks / 4, "dead ends: {} of {walks}", all.dead_ends);
}
