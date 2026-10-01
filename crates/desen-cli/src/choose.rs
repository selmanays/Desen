//! A numbered-choice probe over the ordinary editor API (MVP 2 H0).
//! Only core-offered literal/name inputs accept text. No source parser is
//! exposed by the session; drafts commit through the same typed commands.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use desen_core::editor::{Command, CommandKind, Editor, InputKind, Pick, Query, Rejection, Target, ThingRef};
use desen_core::syntax::document::{Content, FileKind};
use desen_core::syntax::format_package;

use crate::package;

pub const USAGE: &str = "desen choose --package <dir> --output <new-dir>";

pub fn run(args: &[String]) -> Result<(), String> {
    let mut package = None;
    let mut output = None;
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        let field = match flag.as_str() {
            "--package" => &mut package,
            "--output" => &mut output,
            _ => return Err(format!("unknown option `{flag}`; {USAGE}")),
        };
        let value = args.next().ok_or_else(|| format!("{flag} needs a folder; {USAGE}"))?;
        if field.replace(PathBuf::from(value)).is_some() {
            return Err(format!("{flag} can be given once; {USAGE}"));
        }
    }
    let source = package.ok_or_else(|| format!("--package is required; {USAGE}"))?;
    let output = output.ok_or_else(|| format!("--output is required; {USAGE}"))?;
    if output.exists() {
        return Err("the output folder must not exist".into());
    }
    let (files, irregular) = package::read_files(&source).map_err(|e| e.to_string())?;
    if !irregular.is_empty() {
        return Err(format!("the package has non-regular entries: {irregular:?}"));
    }
    let contents =
        files.iter().map(|(path, bytes)| (path.clone(), Content::from_bytes(path, bytes.clone()))).collect();
    let folder = desen_core::syntax::read_folder(contents, &[]);
    let mut diagnostics = folder.diagnostics.clone();
    if folder.has_manifest {
        diagnostics.extend(desen_core::check::check_package(&folder.package));
    }
    if diagnostics.iter().any(|d| d.is_error()) {
        return Err(format!("the source package has errors: {diagnostics:?}"));
    }
    if !folder.has_manifest {
        return Err("the source package could not be read".into());
    }
    let attachments = files.into_iter().filter(|(name, _)| FileKind::of_path(name).is_none()).collect();
    let mut session =
        Session { editor: Editor::from_folder(&folder), metrics: Metrics::default(), attachments };
    session.play(&mut io::stdin().lock(), &mut io::stdout().lock(), &output)
}

#[derive(Default)]
struct Metrics {
    choices: usize,
    commands: usize,
    refused: usize,
    names: usize,
    literals: usize,
    sets: Vec<usize>,
    query_time: Duration,
}

struct Session {
    editor: Editor,
    metrics: Metrics,
    attachments: package::Files,
}

enum Step {
    Question(Query),
    Axis(ThingRef),
    Apply(Command),
}

impl Session {
    fn play(&mut self, input: &mut impl BufRead, out: &mut impl Write, output: &Path) -> Result<(), String> {
        writeln!(out, "Choose a number. Text is accepted only for a selected literal or name.")
            .map_err(io_error)?;
        let mut query = Query::Command;
        // The drafts a value or key draft passed through, so a dead end can step back.
        let mut history: Vec<Query> = Vec::new();
        loop {
            if query == Query::Command {
                history.clear();
            }
            let key_draft = match &query {
                Query::KeyPart(draft) => Some(draft.clone()),
                _ => None,
            };
            if let Some(draft) = key_draft.as_ref().filter(|draft| draft.is_complete()) {
                match self.editor.finish_key(draft).and_then(|line| self.editor.begin_value(&line)) {
                    Ok(draft) => query = Query::ValuePart(draft),
                    Err(refusal) => {
                        self.refused(refusal, out)?;
                        query = Query::Command;
                    }
                }
                continue;
            }
            let draft = match &query {
                Query::ValuePart(draft) => Some(draft.clone()),
                _ => None,
            };
            if let Some(draft) = draft.as_ref().filter(|draft| draft.is_complete()) {
                match self.editor.finish_value(draft) {
                    Ok(command) => {
                        match confirm(input, out, "Apply completed value")? {
                            Some(true) => self.apply(&command, out)?,
                            Some(false) => {}
                            None => break,
                        }
                        query = Query::Command;
                        continue;
                    }
                    Err(refusal) => {
                        self.refused(refusal, out)?;
                        query = Query::Command;
                        continue;
                    }
                }
            }
            let now = Instant::now();
            let choices = self.editor.options(&query);
            self.metrics.query_time += now.elapsed();
            self.metrics.sets.push(choices.len());
            writeln!(out, "question: {}", question(&query)).map_err(io_error)?;
            for (i, choice) in choices.iter().enumerate() {
                writeln!(out, "{}. {}", i + 1, choice.label).map_err(io_error)?;
            }
            if query == Query::Command {
                writeln!(out, "e. Export\nq. Quit").map_err(io_error)?;
            } else {
                if !history.is_empty() {
                    writeln!(out, "b. Back").map_err(io_error)?;
                }
                writeln!(out, "0. Cancel").map_err(io_error)?;
            }
            writeln!(out, "number>").map_err(io_error)?;
            out.flush().map_err(io_error)?;
            let Some(selection) = read(input)? else { break };
            if query == Query::Command {
                match selection.as_str() {
                    "q" => break,
                    "e" => {
                        export(&self.editor, &self.attachments, output)?;
                        writeln!(out, "Exported to {}", output.display()).map_err(io_error)?;
                        break;
                    }
                    _ => {}
                }
            } else if selection == "0" {
                query = Query::Command;
                continue;
            } else if selection == "b"
                && let Some(previous) = history.pop()
            {
                query = previous;
                continue;
            }
            let Some(choice) =
                selection.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|i| choices.get(i))
            else {
                writeln!(out, "Choose a displayed number.").map_err(io_error)?;
                continue;
            };
            self.metrics.choices += 1;
            let step = if let Pick::Input(field) = &choice.pick {
                writeln!(out, "literal: {}\ntext>", field.kind.label()).map_err(io_error)?;
                out.flush().map_err(io_error)?;
                let Some(text) = read(input)? else { break };
                if field.kind == InputKind::Name {
                    self.metrics.names += 1;
                } else {
                    self.metrics.literals += 1;
                }
                if let Some(draft) = &key_draft {
                    self.editor
                        .complete_key_input(draft, field, &text)
                        .map(|next| Step::Question(Query::KeyPart(next)))
                } else {
                    match &draft {
                        Some(draft) => self
                            .editor
                            .complete_value_input(draft, field, &text)
                            .map(|next| Step::Question(Query::ValuePart(next))),
                        None => self.editor.complete(&query, field, &text).map(Step::Apply),
                    }
                }
            } else if let Some(draft) = &key_draft {
                self.editor.choose_key(draft, &choice.pick).map(|next| Step::Question(Query::KeyPart(next)))
            } else if let Some(draft) = &draft {
                self.editor
                    .choose_value(draft, &choice.pick)
                    .map(|next| Step::Question(Query::ValuePart(next)))
            } else {
                advance(&self.editor, &query, &choice.pick)
            };
            match step {
                Ok(Step::Question(next)) => {
                    if matches!(query, Query::ValuePart(_) | Query::KeyPart(_))
                        && matches!(next, Query::ValuePart(_) | Query::KeyPart(_))
                    {
                        history.push(query.clone());
                    }
                    query = next;
                }
                Ok(Step::Axis(thing)) => {
                    let Some(next) = axis(input, out, &thing)? else { break };
                    query = next;
                }
                Ok(Step::Apply(command)) => {
                    if matches!(query, Query::PlaceX(_) | Query::PlaceY(_)) {
                        match confirm(input, out, "Apply completed command")? {
                            Some(true) => self.apply(&command, out)?,
                            Some(false) => {}
                            None => break,
                        }
                    } else {
                        self.apply(&command, out)?;
                    }
                    query = Query::Command;
                }
                Err(refusal) => self.refused(refusal, out)?,
            }
        }
        let mut sets = self.metrics.sets.clone();
        sets.sort();
        writeln!(
            out,
            "metrics: choices={}, commands={}, refused={}, names={}, literals={}, code=0, option_max={}, option_median={}, query_ms={:.2}",
            self.metrics.choices,
            self.metrics.commands,
            self.metrics.refused,
            self.metrics.names,
            self.metrics.literals,
            sets.last().copied().unwrap_or(0),
            sets.get(sets.len() / 2).copied().unwrap_or(0),
            self.metrics.query_time.as_secs_f64() * 1000.0,
        )
        .map_err(io_error)
    }

    fn apply(&mut self, command: &Command, out: &mut impl Write) -> Result<(), String> {
        match self.editor.apply(command) {
            Ok(editor) => {
                self.editor = editor;
                self.metrics.commands += 1;
                writeln!(out, "Applied.").map_err(io_error)
            }
            Err(refusal) => self.refused(refusal, out),
        }
    }

    fn refused(&mut self, refusal: Rejection, out: &mut impl Write) -> Result<(), String> {
        self.metrics.refused += 1;
        writeln!(out, "Refused: {}", refusal.message).map_err(io_error)
    }
}

fn advance(editor: &Editor, query: &Query, pick: &Pick) -> Result<Step, Rejection> {
    let question = |query| Ok(Step::Question(query));
    let apply = |command| Ok(Step::Apply(command));
    match (query, pick) {
        (Query::Command, Pick::Command(kind)) => question(match kind {
            CommandKind::Open => Query::OpenPage,
            CommandKind::Select => Query::SelectTarget,
            CommandKind::Add => Query::AddPlacement,
            CommandKind::Set => Query::SetTarget(None),
            CommandKind::Remove => Query::RemoveTarget,
            CommandKind::Move => Query::MoveTarget,
            CommandKind::Delete => Query::DeleteTarget,
            CommandKind::Create => Query::CreateKind,
            CommandKind::Rename => Query::RenameTarget,
            CommandKind::Place => Query::PlaceTarget,
            CommandKind::SetEntry => Query::SetEntryTarget,
        }),
        (Query::OpenPage, Pick::Page(page)) => apply(Command::Open(page.clone())),
        (Query::SelectTarget, Pick::Selection(thing)) => apply(Command::Select(thing.clone())),
        (Query::AddPlacement, Pick::Placement(placement)) => apply(Command::Add(placement.clone())),
        (Query::SetTarget(_), Pick::Level(level)) => question(Query::SetTarget(Some(level.clone()))),
        (Query::SetTarget(_), Pick::Handler(path)) => {
            let thing = editor.selection().ok_or_else(|| Rejection {
                message: "Select a Thing before constructing its handler key.".into(),
                diagnostics: Vec::new(),
            })?;
            editor.begin_key(thing, path).map(|draft| Step::Question(Query::KeyPart(draft)))
        }
        (Query::SetTarget(_), Pick::Line(line)) => {
            editor.begin_value(line).map(|draft| Step::Question(Query::ValuePart(draft)))
        }
        (Query::RemoveTarget, Pick::Line(line)) => apply(Command::Remove(line.clone())),
        (Query::MoveTarget, Pick::Target(Target::Thing(thing))) => {
            question(Query::MovePlacement(thing.clone()))
        }
        (Query::MovePlacement(thing), Pick::Placement(placement)) => {
            apply(Command::Move(thing.clone(), placement.clone()))
        }
        (Query::DeleteTarget, Pick::Target(target)) => apply(Command::Delete(target.clone())),
        (Query::RenameTarget, Pick::Target(target)) => question(Query::RenameName(target.clone())),
        (Query::RenameName(target), Pick::Name(name)) => apply(Command::Rename(target.clone(), name.clone())),
        (Query::CreateKind, Pick::Kind(kind)) => question(Query::CreateName(*kind)),
        (Query::CreateName(kind), Pick::Name(name)) => apply(Command::Create(*kind, name.clone())),
        (Query::PlaceTarget, Pick::Target(Target::Thing(thing))) => Ok(Step::Axis(thing.clone())),
        (Query::SetEntryTarget, Pick::Entry(entry)) => apply(Command::SetEntry(entry.clone())),
        _ => Err(Rejection {
            message: "this choice has no command continuation".into(),
            diagnostics: Vec::new(),
        }),
    }
}

fn axis(input: &mut impl BufRead, out: &mut impl Write, thing: &ThingRef) -> Result<Option<Query>, String> {
    loop {
        writeln!(out, "1. X\n2. Y\n0. Cancel\nnumber>").map_err(io_error)?;
        out.flush().map_err(io_error)?;
        match read(input)?.as_deref() {
            Some("1") => return Ok(Some(Query::PlaceX(thing.clone()))),
            Some("2") => return Ok(Some(Query::PlaceY(thing.clone()))),
            Some("0") => return Ok(Some(Query::Command)),
            None => return Ok(None),
            _ => writeln!(out, "Choose 0, 1 or 2.").map_err(io_error)?,
        }
    }
}

fn confirm(input: &mut impl BufRead, out: &mut impl Write, label: &str) -> Result<Option<bool>, String> {
    loop {
        writeln!(out, "1. {label}\n0. Cancel\nnumber>").map_err(io_error)?;
        out.flush().map_err(io_error)?;
        match read(input)?.as_deref() {
            Some("1") => return Ok(Some(true)),
            Some("0") => return Ok(Some(false)),
            None => return Ok(None),
            _ => writeln!(out, "Choose 0 or 1.").map_err(io_error)?,
        }
    }
}

fn read(input: &mut impl BufRead) -> Result<Option<String>, String> {
    let mut line = String::new();
    if input.read_line(&mut line).map_err(io_error)? == 0 {
        return Ok(None);
    }
    Ok(Some(line.trim_end_matches(['\r', '\n']).to_string()))
}

fn export(editor: &Editor, attachments: &package::Files, output: &Path) -> Result<(), String> {
    if editor.canonical_bytes().is_none() {
        return Err("the document has no normal form".into());
    }
    let files = format_package(editor.document()).into_iter().map(|(path, text)| (path, text.into_bytes()));
    std::fs::create_dir(output).map_err(io_error)?;
    for (path, bytes) in files.chain(attachments.iter().cloned()) {
        let path = output.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(io_error)?;
        }
        let mut file =
            std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(io_error)?;
        file.write_all(&bytes).map_err(io_error)?;
    }
    Ok(())
}

fn question(query: &Query) -> String {
    match query {
        Query::Command => "Command".into(),
        Query::OpenPage => "File to open".into(),
        Query::SelectTarget => "Thing to select".into(),
        Query::AddPlacement => "New Thing placement".into(),
        Query::SetTarget(_) => "Property or argument".into(),
        Query::ValuePart(draft) => format!("Value for {}", draft.line().key),
        Query::KeyPart(draft) => format!("Key for {}", draft.handler()),
        Query::SetValue(line) => format!("Value for {}", line.key),
        Query::RemoveTarget => "Line to remove".into(),
        Query::MoveTarget => "Thing to move".into(),
        Query::MovePlacement(_) => "New placement".into(),
        Query::DeleteTarget => "Thing or file to delete".into(),
        Query::RenameTarget => "Thing or file to rename".into(),
        Query::RenameName(_) | Query::CreateName(_) => "Name".into(),
        Query::CreateKind => "File kind".into(),
        Query::PlaceTarget => "Root Thing to position".into(),
        Query::PlaceX(_) => "Canvas x".into(),
        Query::PlaceY(_) => "Canvas y".into(),
        Query::SetEntryTarget => "Entry Screen".into(),
    }
}

fn io_error(error: io::Error) -> String {
    error.to_string()
}
