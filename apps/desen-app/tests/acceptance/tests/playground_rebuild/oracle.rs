//! The command-level oracle: the script replayed in the playground's state
//! from the editor at launch, every act through `run-command` (or New
//! project), and the package it leaves written with `format-package`.

use std::collections::BTreeMap;

use desen_core::syntax::document::Content;
use desen_core::syntax::lines::print_package;
use desen_core::value::Value;

use super::notes::{Stripped, strip_notes};
use super::script::{Mistake, Step};
use super::ui::{self, Outcome, Ui};

/// A package's files, by path.
pub type Files = BTreeMap<String, Vec<u8>>;

/// `format-package(document).files`: the canonical `.dsn` files of the
/// document's normal form and its assets; empty when a node has no normal
/// form.
pub fn format_package(document: &Value) -> Files {
    files(&ui::written(document))
}

fn files(written: &desen_core::eval::package_map::Written) -> Files {
    let Some(printed) = print_package(&written.package) else { return Files::new() };
    printed
        .files
        .into_iter()
        .map(|(path, text)| (path, text.into_bytes()))
        .chain(written.files.iter().map(|(path, content)| {
            (path.clone(), content.bytes().expect("the package file has embedded bytes").to_vec())
        }))
        .collect()
}

/// `format-package(strip-notes(parse-package(K).document)).files`, and the
/// notes stripped.
pub fn expected(key: Vec<(String, Content)>) -> (Files, Vec<Stripped>) {
    let (document, _) = ui::parsed(key);
    let mut written = ui::written(&document);
    let stripped = strip_notes(&mut written.package);
    (files(&written), stripped)
}

/// What one mistake did.
pub struct MistakeOutcome {
    pub step: usize,
    pub mistake: Mistake,
    pub outcome: Outcome,
    /// Whether the document, the open page, the selection and the pending
    /// rows are as they were before it.
    pub unchanged: bool,
    /// How many commands it ran through `run-command`.
    pub commands: usize,
}

pub struct Replay {
    pub files: Files,
    /// Every act that did not do what the script says, by step number.
    pub failures: Vec<String>,
    pub mistakes: Vec<MistakeOutcome>,
}

/// Replays the script from the editor at launch with K open. Every act
/// must change the editor's state; every mistake must change nothing.
pub fn replay(key: Vec<(String, Content)>, steps: &[Step]) -> Replay {
    let mut ui = Ui::launch(key);
    let mut failures = Vec::new();
    let mut mistakes = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let before = ui.clone();
        let outcome = step.act.perform(&mut ui);
        match step.mistake {
            Some(mistake) => {
                let unchanged = ui.document == before.document
                    && ui.page == before.page
                    && ui.selection == before.selection
                    && ui.pending == before.pending;
                let commands = ui.commands - before.commands;
                mistakes.push(MistakeOutcome { step: i + 1, mistake, outcome, unchanged, commands });
            }
            None if outcome == Outcome::Done => {}
            None => failures.push(format!("{}. {}: {outcome:?}", i + 1, step.act.describe())),
        }
    }
    Replay { files: format_package(&ui.document), failures, mistakes }
}
