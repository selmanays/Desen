//! The human short run (app/docs/human-run.md): the steps of the rebuild
//! script S that start a new project and build `tool-button` with its
//! examples and the editor definition's toolbar with its buttons.
//!
//! The short run is cut from S, never written by hand. A step stays when
//! the thing it acts on is in [`SCOPE`]: a scope thing, one inside it, or
//! one on the way to it (created and named only, never selected for its
//! lines). A Pages or + Page step stays when a step it opens
//! the way for stays. The steps are then played from the editor at launch:
//! a line the editor refuses there, because it reads the editor's own
//! state that the short run does not build (such as `$tool`), is left out
//! and named, with the key row that only asked for its pending row.

use desen_core::syntax::document::Content;

use super::script::{Act, Step};
use super::ui::{self, Outcome, Ui};

/// What the short run builds: these things, with everything inside them.
pub const SCOPE: [&str; 3] = [
    "templates/tool-button.dsn#tool-button",
    "templates/toolbar.dsn#toolbar",
    "templates/editor-workspace.dsn#editor-workspace/stage/toolbar",
];

/// Whether `thing` is a scope thing or inside one: its lines are built.
pub fn builds(thing: &str) -> bool {
    SCOPE.iter().any(|s| thing == *s || thing.starts_with(&format!("{s}/")))
}

/// Whether `thing` is built or on the way to a scope thing.
fn in_scope(thing: &str) -> bool {
    builds(thing) || SCOPE.iter().any(|s| s.starts_with(&format!("{thing}/")))
}

pub struct ShortRun {
    pub steps: Vec<Step>,
    /// The lines of the scope's things the short run leaves out, as
    /// `<thing>@<key>: <text>`, with why the editor refused them.
    pub left_out: Vec<(String, String)>,
}

/// Cuts the short run from S; `key` is K's files.
pub fn cut(script: &[Step], key: Vec<(String, Content)>) -> ShortRun {
    // The thing each step leaves selected, in the full run.
    let mut full = Ui::launch(key.clone());
    let selected: Vec<Option<String>> = script
        .iter()
        .map(|step| {
            step.act.perform(&mut full);
            full.selection.clone()
        })
        .collect();
    let mut keep = vec![false; script.len()];
    for i in (0..script.len()).rev() {
        let subject = selected[i].as_deref().unwrap_or_default();
        keep[i] = step_stays(script, &keep, i, subject);
    }
    let kept: Vec<Step> = script.iter().zip(&keep).filter(|(_, k)| **k).map(|(s, _)| s.clone()).collect();

    // The lines the editor refuses when the short run is played alone.
    let mut short = Ui::launch(key.clone());
    let mut refused = vec![None; kept.len()];
    let mut unchanged = vec![false; kept.len()];
    for (i, step) in kept.iter().enumerate() {
        match step.act.perform(&mut short) {
            Outcome::Refused(why) => {
                refused[i] = Some((short.selection.clone().unwrap_or_default(), why));
            }
            Outcome::Unchanged => unchanged[i] = true,
            _ => {}
        }
    }
    let mut steps = Vec::new();
    let mut left_out = Vec::new();
    for (i, step) in kept.iter().enumerate() {
        if unchanged[i] {
            continue;
        }
        if let (Some((thing, why)), Act::Set { key, text }) = (&refused[i], &step.act) {
            left_out.push((format!("{thing}@{key}: {text}"), why.clone()));
            continue;
        }
        // A key row whose pending row's line is left out asks for nothing.
        if let Act::Key { path, .. } = &step.act {
            // Its pending row's line follows while the thing stays selected.
            let member = kept[i + 1..]
                .iter()
                .zip(&refused[i + 1..])
                .take_while(|(s, _)| matches!(s.act, Act::Set { .. } | Act::Key { .. }))
                .find(|(s, _)| matches!(&s.act, Act::Set { key, .. } if ui::member_of(key, path)));
            if matches!(member, Some((_, Some(_)))) {
                continue;
            }
        }
        steps.push(step.clone());
    }
    ShortRun { steps, left_out }
}

fn step_stays(script: &[Step], keep: &[bool], i: usize, subject: &str) -> bool {
    let step = &script[i];
    if step.mistake.is_some() {
        return false;
    }
    let next = keep.get(i + 1).copied().unwrap_or(false);
    match &step.act {
        Act::NewProject { .. } => true,
        Act::CreateDeclaration { .. }
        | Act::SetDeclaration { .. }
        | Act::RemoveDeclaration { .. }
        | Act::DeleteDeclaration { .. }
        | Act::ApplyDeclarations => false,
        Act::DeleteWorkspace { .. } | Act::DeleteThing { .. } => false,
        Act::PageName { text } => SCOPE.iter().any(|s| s.starts_with(&format!("pages/{text}.dsn#"))),
        Act::Entry { text } => SCOPE
            .iter()
            .any(|s| s.split_once('#').is_some_and(|(_, p)| p == text || p.starts_with(&format!("{text}/")))),
        Act::Place { .. } => builds(subject),
        Act::Name { .. } => in_scope(subject),
        Act::Set { key, .. } if key == "structure.screen" => in_scope(subject),
        Act::Select { .. } => {
            builds(subject)
                || (next && matches!(script.get(i + 1).map(|s| &s.act), Some(Act::Name { .. })))
                || (i + 1..script.len())
                    .take_while(|&j| matches!(script[j].act, Act::Set { .. } | Act::Key { .. }))
                    .any(|j| keep[j])
        }
        Act::Set { .. } | Act::Key { .. } => builds(subject),
        // The thing Add or AddRoot makes is named by
        // the step after it; + Page open a page whose root
        // that step selects.
        Act::Add { .. } | Act::AddRoot | Act::Create { .. } => next,
        // A page stays open until the next page act: it stays when a step
        // on it stays.
        Act::Open { .. } => (i + 1..script.len())
            .take_while(|&j| {
                !matches!(script[j].act, Act::Open { .. } | Act::Create { .. } | Act::NewProject { .. })
            })
            .any(|j| keep[j]),
    }
}

/// The act as the founder does it, in Turkish (docs are Turkish).
pub fn describe(act: &Act) -> String {
    let path = |identity: &str| identity.split_once('#').map_or(identity, |(_, p)| p).to_string();
    match act {
        Act::NewProject { identity } => {
            format!(
                "Project: New project'e bas; pencerede `Package (owner/name)` alanına `{identity}` yaz, Create project'e bas."
            )
        }
        Act::CreateDeclaration { .. }
        | Act::SetDeclaration { .. }
        | Act::RemoveDeclaration { .. }
        | Act::DeleteDeclaration { .. }
        | Act::ApplyDeclarations => act.describe(),
        Act::Create { kind } if kind == "template" => "Templates: + Template'e bas.".into(),
        Act::Create { .. } => "Pages: + Page'e bas.".into(),
        Act::PageName { text } => format!("Pages: açık sayfanın adına çift tıkla, `{text}` yaz, Enter."),
        Act::AddRoot => "Layers: + Thing'e bas.".into(),
        Act::Entry { text } => format!("Project, Entry: `{text}` yaz, Enter."),
        Act::Place { x, y } => format!("Canvas X'e `{x}`, Canvas Y'ye `{y}` yaz; her birinde Enter."),
        Act::Open { file } => format!(
            "{}: `{}` satırına bas.",
            if file.starts_with("templates/") { "Templates" } else { "Pages" },
            file.rsplit('/').next().unwrap().strip_suffix(".dsn").unwrap()
        ),
        Act::DeleteWorkspace { file } => {
            format!("Pages veya Templates: `{file}` aç, Delete'e bas, silmeyi onayla.")
        }
        Act::DeleteThing { thing } => format!("Layers: `{thing}` seç, toolbar'da Delete'e bas."),

        Act::Select { thing } => format!("Layers: `{}` satırına bas.", path(thing)),
        Act::Add { inside } => format!("Toolbar: Add'e bas. Layers: `{}` satırına bas.", path(inside)),
        Act::Name { text } => format!("Properties, Name: `{text}` yaz, Enter."),
        Act::Set { key, text } => format!("Properties, `{key}`: `{text}` yaz, Enter."),
        Act::Key { path, form, part } => format!("Properties, `{path}{form}`: `{part}` yaz, Enter."),
    }
}

/// The checklist block of app/docs/human-run.md.
pub fn checklist(run: &ShortRun) -> String {
    let mut out = String::new();
    for (i, step) in run.steps.iter().enumerate() {
        out.push_str(&format!("{}. [ ] {}\n", i + 1, describe(&step.act)));
    }
    out.push_str(
        "\nKısa koşunun yazmadığı satırlar (editor'ün kendi state'ini okurlar; tam kurulumda vardır):\n",
    );
    for (line, _) in &run.left_out {
        let line = line.split_once('#').map_or(line.as_str(), |(_, p)| p);
        out.push_str(&format!("- `{line}`\n"));
    }
    out
}
