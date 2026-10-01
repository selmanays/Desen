//! Offered value choices come from a quick type and structure check, not a
//! search for a completion (08 §8.6 item 4), so a choice can leave a draft
//! that no further choice finishes: a dead end. Random walks over typed
//! lines count them. Every value a walk finishes must be globally valid.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use desen_core::editor::{Editor, InputKind, LineRef, Page, Pick, Query, ThingRef};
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
        InputKind::Path => "a.b",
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
    /// Dead ends by the labels that led to them, to see what produces them.
    trails: BTreeMap<String, usize>,
}

const LINES: [&str; 12] = [
    "existence.visible",
    "scroll.offset",
    "geometry.size.width",
    "geometry.size.height",
    "content.text.value",
    "appearance.opacity",
    "appearance.background",
    "layout.flow",
    "layout.gap",
    "structure.each",
    "motion.transition.properties",
    "state.local",
];

const WALKS: usize = 150;
const DEPTH: usize = 20;

#[test]
fn random_walks_finish_globally_valid_values_and_count_their_dead_ends() {
    let base = editor();
    let mut total = Outcome::default();
    let mut lines = 0;
    for (index, key) in LINES.iter().enumerate() {
        let line = LineRef::new(&target(), key);
        let Ok(first) = base.begin_value(&line) else { continue };
        lines += 1;
        let mut rng = Rng(0xD0_0000 + index as u64);
        for _ in 0..WALKS {
            let mut draft = first.clone();
            let mut trail: Vec<String> = Vec::new();
            let mut done = false;
            for _ in 0..DEPTH {
                if draft.is_complete() {
                    let command = base.finish_value(&draft).unwrap_or_else(|rejection| {
                        panic!("{key}: a complete draft cannot finish: {rejection:?} after {trail:?}")
                    });
                    let after = base
                        .apply(&command)
                        .unwrap_or_else(|rejection| panic!("{key}: {command:?} is refused: {rejection:?}"));
                    assert!(
                        after.errors().is_empty(),
                        "{key}: {command:?} adds errors: {:?}",
                        after.errors()
                    );
                    total.finished += 1;
                    done = true;
                    break;
                }
                let options = base.options(&Query::ValuePart(draft.clone()));
                if options.is_empty() {
                    total.dead_ends += 1;
                    *total.trails.entry(format!("{key}: {}", trail.join(" > "))).or_default() += 1;
                    done = true;
                    break;
                }
                // Finishing early is as likely as any other step.
                let choice = options
                    .iter()
                    .find(|choice| matches!(choice.pick, Pick::Finish) && rng.below(2) == 0)
                    .unwrap_or_else(|| &options[rng.below(options.len())]);
                let next = match &choice.pick {
                    Pick::Input(input) => base.complete_value_input(&draft, input, text_for(input.kind)),
                    pick => base.choose_value(&draft, pick),
                };
                match next {
                    Ok(next) => {
                        trail.push(choice.label.clone());
                        draft = next;
                    }
                    Err(_) => total.rejected_inputs += 1,
                }
            }
            if !done {
                total.too_long += 1;
            }
        }
    }
    let walks = lines * WALKS;
    eprintln!(
        "dead ends: {} of {walks} walks over {lines} lines; finished {}, too long {}, rejected inputs {}",
        total.dead_ends, total.finished, total.too_long, total.rejected_inputs
    );
    for (trail, count) in &total.trails {
        eprintln!("  dead end x{count}: {trail}");
    }
    assert!(lines >= 8, "too few lines can start a draft: {lines}");
    assert!(total.finished > walks / 4, "walks rarely finish: {} of {walks}", total.finished);
}
