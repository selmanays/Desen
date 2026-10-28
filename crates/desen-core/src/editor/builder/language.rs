//! Pure language access to the actual native builder. The state is an answer
//! transcript tied to the immutable input document. The prepared document's
//! optional cache holds the native cursor; cache misses replay only typed steps.

use std::rc::{Rc, Weak};

use super::{BuilderPick, BuilderQuestion, ReferenceBrowser, ReferenceOperand, Rejection, ValueBuilder};
use crate::editor::Editor;
use crate::eval::{EvalError, EvalResult, limits};
use crate::value::{Record, Value};

const OPERATIONS: &[&str] = &[
    "start",
    "answer",
    "references",
    "use-reference",
    "reference-operation",
    "reference-back",
    "reference-cancel",
    "finish",
    "close",
];

pub fn value_builder_operations() -> &'static [&'static str] {
    OPERATIONS
}

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(name, value)| (name.into(), value)).collect())
}

fn refusal(message: impl Into<String>) -> Rejection {
    Rejection::new(message)
}
fn domain(message: impl Into<String>) -> EvalError {
    EvalError::new("R7005", message)
}

fn fields(value: &Value) -> Result<&Record, Rejection> {
    if let Value::Record(fields) = value {
        Ok(fields)
    } else {
        Err(refusal("A builder request is a record."))
    }
}

fn text<'a>(fields: &'a Record, name: &str) -> Result<&'a str, Rejection> {
    match fields.get(name) {
        Some(Value::Text(value) | Value::Symbol(value)) => Ok(value),
        _ => Err(refusal(format!("The builder field `{name}` is text."))),
    }
}

fn optional_text<'a>(fields: &'a Record, name: &str) -> Result<Option<&'a str>, Rejection> {
    match fields.get(name) {
        None | Some(Value::None) => Ok(None),
        Some(Value::Text(value)) => Ok(Some(value)),
        _ => Err(refusal(format!("The builder field `{name}` is optional text."))),
    }
}

fn path(fields: &Record) -> Result<Vec<String>, Rejection> {
    match fields.get("path") {
        None | Some(Value::None) => Ok(Vec::new()),
        Some(Value::List(items)) if items.len() <= crate::syntax::lexer::MAX_NESTING => items
            .iter()
            .map(|value| {
                if let Value::Text(id) = value {
                    Ok(id.to_string())
                } else {
                    Err(refusal("A reference path contains offered text IDs."))
                }
            })
            .collect(),
        _ => Err(refusal("The reference path exceeds the source nesting limit or is not a list.")),
    }
}

/// Live requests and reconstructed transcript steps share this one boundary.
fn request_fields(value: &Value) -> Result<&Record, Rejection> {
    let request = fields(value)?;
    if request.iter().any(|(name, _)| {
        !matches!(
            &**name,
            "op" | "target" | "part" | "choice" | "text" | "path" | "operation" | "question-id"
        )
    }) {
        return Err(refusal("A builder request contains an unknown field."));
    }
    text(request, "op")?;
    Ok(request)
}

fn add_cost(left: u64, right: u64) -> EvalResult<u64> {
    left.checked_add(right).ok_or_else(|| EvalError::new("R7201", "The builder work cost overflows."))
}

use crate::eval::limits::ValueWork as Work;

trait BuilderWork {
    fn before_native(&mut self, cursor: &Cursor) -> EvalResult<()>;
}
impl BuilderWork for Work<'_> {
    /// Builder policy stays here; the deep native walk is shared by other
    /// document operations through eval::limits::ValueWork.
    fn before_native(&mut self, cursor: &Cursor) -> EvalResult<()> {
        self.charge(1)?;
        self.validate(&cursor.builder.draft())?;
        if let Some(operand) = cursor.operand() {
            self.validate(&operand.display_draft().map_err(|error| domain(error.message))?)?;
        }
        self.charge(1)
    }
}

#[derive(Clone)]
enum Navigation {
    Browse(ReferenceBrowser),
    Operand(ReferenceOperand),
}

#[derive(Clone)]
struct Cursor {
    editor: Editor,
    builder: ValueBuilder,
    navigation: Option<Navigation>,
}

impl Cursor {
    fn start(editor: Editor, target: &str, part: Option<&str>) -> Result<Self, Rejection> {
        let builder = editor.builder_at(target, part)?;
        Ok(Self { editor, builder, navigation: None })
    }

    fn operand(&self) -> Option<ReferenceOperand> {
        match &self.navigation {
            Some(Navigation::Operand(operand)) => Some(operand.clone()),
            Some(Navigation::Browse(browser)) => browser.operand(),
            None => None,
        }
    }

    fn question(&self) -> Option<BuilderQuestion> {
        self.operand().map_or_else(|| self.builder.question(), |operand| operand.question())
    }

    fn references(&self, path: &[String]) -> Result<ReferenceBrowser, Rejection> {
        let mut browser = match &self.navigation {
            Some(Navigation::Browse(browser)) => browser.clone(),
            Some(Navigation::Operand(operand)) => operand.references()?,
            None => self.builder.references()?,
        };
        for id in path {
            let entry = browser
                .entries()
                .iter()
                .enumerate()
                .find(|(index, _)| index.to_string() == *id)
                .map(|(_, entry)| entry.clone())
                .ok_or_else(|| refusal("This reference ID is not offered."))?;
            browser = browser.open(&entry)?;
        }
        Ok(browser)
    }

    fn completed(operand: ReferenceOperand) -> Result<Navigation, Rejection> {
        if operand.question().is_some() {
            Ok(Navigation::Operand(operand))
        } else {
            operand.finish().map(Navigation::Browse)
        }
    }

    /// Fingerprints the real native question and navigation, not a client view.
    /// Delimited lengths prevent labels, source or IDs from sharing an encoding.
    fn question_id(&self) -> Result<String, Rejection> {
        let mut bytes = Vec::new();
        let mut add = |text: &str| {
            bytes.extend_from_slice(&(text.len() as u64).to_be_bytes());
            bytes.extend_from_slice(text.as_bytes());
        };
        add(&self.builder.target().identity());
        add(&self.builder.formatted_draft().ok_or_else(|| refusal("The draft has no source form."))?);
        if let Some(question) = self.question() {
            add(&question.expected.map_or_else(String::new, |ty| ty.to_string()));
            for choice in question.choices {
                add(&choice.label);
                if let BuilderPick::Input(kind) = choice.pick {
                    add(kind.name());
                } else {
                    add("");
                }
            }
        } else {
            add("complete");
        }
        match &self.navigation {
            None => add("main"),
            Some(Navigation::Operand(operand)) => {
                add("operand");
                let source = crate::syntax::format_value("value", &operand.display_draft()?, true)
                    .ok_or_else(|| refusal("The operand has no source form."))?;
                add(&source);
            }
            Some(Navigation::Browse(browser)) => {
                add("browse");
                if let Some(current) = browser.current() {
                    add(&current.label);
                    add(&current.ty.to_string());
                }
                for entry in browser.entries() {
                    add(&entry.label);
                    add(&entry.ty.to_string());
                }
                for operation in browser.operations() {
                    add(&operation.label);
                    add(operation.kind());
                }
            }
        }
        Ok(crate::base::sha256::to_hex(&crate::base::sha256::sha256(&bytes)))
    }

    fn view(&self) -> Result<Record, Rejection> {
        let Value::Record(view) = self.builder.state_value()? else {
            return Err(refusal("The builder has no native value view."));
        };
        let mut view = (*view).clone();
        view.insert("question".into(), super::adapter::question(self.question()));
        view.insert("question-id".into(), Value::text(&self.question_id()?));
        view.insert(
            "navigation".into(),
            match &self.navigation {
                None => Value::None,
                Some(Navigation::Browse(browser)) => {
                    record(vec![("kind", Value::symbol("browse")), ("browser", browser.state_value())])
                }
                Some(Navigation::Operand(operand)) => {
                    record(vec![("kind", Value::symbol("operand")), ("operand", operand.state_value()?)])
                }
            },
        );
        Ok(view)
    }

    fn step(&self, request: &Value) -> Result<Self, Rejection> {
        let request = request_fields(request)?;
        let operation = text(request, "op")?;
        if text(request, "question-id")? != self.question_id()? {
            return Err(refusal("The builder question changed before this answer."));
        }
        let mut next = self.clone();
        match operation {
            "answer" => {
                let answer = record(vec![
                    ("choice", Value::text(text(request, "choice")?)),
                    ("text", optional_text(request, "text")?.map_or(Value::None, Value::text)),
                ]);
                if let Some(operand) = self.operand() {
                    next.navigation = Some(Self::completed(operand.answer_value(&answer)?)?);
                } else {
                    next.builder = self.builder.answer_value(&answer)?;
                    next.navigation = None;
                }
            }
            "use-reference" => {
                let builder = self.references(&path(request)?)?.use_current()?;
                if let Some(operand) = ReferenceOperand::resume(builder.clone()) {
                    next.navigation = Some(Self::completed(operand)?);
                } else {
                    next.builder = builder;
                    next.navigation = None;
                }
            }
            "reference-operation" => {
                let browser = self.references(&path(request)?)?;
                next.navigation =
                    Some(Self::completed(browser.begin_value(&Value::text(text(request, "operation")?))?)?);
            }
            "reference-back" => {
                let path = path(request)?;
                let browser = if path.is_empty() {
                    if let Some(Navigation::Operand(operand)) = &self.navigation {
                        operand.back()?
                    } else {
                        self.references(&path)?
                            .parent()
                            .ok_or_else(|| refusal("This browser is at its root."))?
                    }
                } else {
                    self.references(&path)?.parent().ok_or_else(|| refusal("This browser is at its root."))?
                };
                next.navigation = Some(Navigation::Browse(browser));
            }
            "reference-cancel" => next.navigation = None,
            _ => return Err(refusal("Choose an offered builder operation.")),
        }
        Ok(next)
    }
}

#[derive(Default)]
pub(in crate::editor) struct LanguageCache {
    state: Weak<Record>,
    cursor: Option<Cursor>,
    view: Option<Record>,
    history_cost: u64,
}

/// Generated native views and source are checked and charged while produced.
fn measured_view(cursor: &Cursor, work: &mut Work<'_>) -> EvalResult<Record> {
    work.before_native(cursor)?;
    let view = cursor.view().map_err(|error| domain(error.message))?;
    work.validate(&Value::record(view.clone()))?;
    if let Some(Value::Text(source)) = view.get("source") {
        work.charge((source.len() as u64).div_ceil(16))?;
    }
    if let Some(operand) = cursor.operand() {
        work.charge(1)?;
        let draft = operand.display_draft().map_err(|error| domain(error.message))?;
        work.validate(&draft)?;
        let source = crate::syntax::format_value("value", &draft, true)
            .ok_or_else(|| domain("The operand has no source form."))?;
        work.charge((source.len() as u64).div_ceil(16))?;
        limits::check_text(&source)?;
    }
    Ok(view)
}

fn output(
    state: Value,
    view: Option<&Record>,
    refusal: Option<&str>,
    command: Value,
    browser: Option<Value>,
    work: &mut Work<'_>,
) -> EvalResult<(Value, u64)> {
    let mut view = view.cloned().unwrap_or_else(|| {
        ["target", "type", "draft", "source", "question", "navigation", "question-id"]
            .into_iter()
            .map(|name| (name.into(), Value::None))
            .collect()
    });
    view.insert("state".into(), state);
    view.insert("refusal".into(), refusal.map_or(Value::None, Value::text));
    view.insert("command".into(), command);
    if let Some(browser) = browser {
        view.insert(
            "navigation".into(),
            record(vec![("kind", Value::symbol("browse")), ("browser", browser)]),
        );
    }
    let result = Value::record(view);
    work.validate(&result)?;
    Ok((result, work.total()))
}

fn remember(
    cache: &std::cell::RefCell<LanguageCache>,
    state: &Value,
    cursor: Cursor,
    view: Record,
    history_cost: u64,
) {
    if let Value::Record(key) = state {
        *cache.borrow_mut() =
            LanguageCache { state: Rc::downgrade(key), cursor: Some(cursor), view: Some(view), history_cost };
    }
}

fn begin(
    editor: Editor,
    target: &str,
    part: Option<&str>,
    document_cost: u64,
    work: &mut Work<'_>,
) -> EvalResult<(Result<Cursor, Rejection>, Option<Record>, u64)> {
    let before = work.total();
    work.charge(document_cost)?;
    work.charge(1)?;
    let cursor = Cursor::start(editor, target, part);
    let view = if let Ok(cursor) = &cursor { Some(measured_view(cursor, work)?) } else { None };
    Ok((cursor, view, work.total() - before))
}

/// The caller's existing VM budget is consulted during value traversal and
/// before native format/check/navigation phases, never after all work finishes.
/// The returned count is informational; the caller must not charge it twice.
pub fn value_builder(
    document: &Value,
    state: &Value,
    request: &Value,
    step: &mut dyn FnMut(u64) -> EvalResult<()>,
) -> EvalResult<(Value, u64)> {
    let mut work = Work::new(step);
    work.validate(state)?;
    let request_cost = work.validate(request)?;
    work.validate(document)?;
    let request_fields = request_fields(request).map_err(|error| domain(error.message))?;
    let operation = text(request_fields, "op").map_err(|error| domain(error.message))?;
    work.charge(1)?;
    let (editor, cache) = crate::editor::run::prepared_builder(document)?;
    let document_cost =
        editor.canonical_bytes().ok_or_else(|| domain("The document has no normal form."))?.div_ceil(16);
    if operation == "close" {
        work.charge(document_cost)?;
        let result = output(Value::None, None, None, Value::None, None, &mut work)?;
        *cache.borrow_mut() = LanguageCache::default();
        return Ok(result);
    }
    let (mut cursor, mut view, target, part, mut steps, mut history_cost) = if operation == "start" {
        let target = text(request_fields, "target").map_err(|error| domain(error.message))?.to_string();
        let part =
            optional_text(request_fields, "part").map_err(|error| domain(error.message))?.map(str::to_string);
        let (cursor, view, cost) = begin(editor.clone(), &target, part.as_deref(), document_cost, &mut work)?;
        match (cursor, view) {
            (Ok(cursor), Some(view)) => (cursor, view, target, part, Vec::new(), cost),
            (Err(error), _) => {
                return output(state.clone(), None, Some(&error.message), Value::None, None, &mut work);
            }
            _ => return Err(domain("The native cursor has no view.")),
        }
    } else {
        let fields = fields(state).map_err(|error| domain(error.message))?;
        if fields.iter().any(|(name, _)| !matches!(&**name, "basis" | "target" | "part" | "steps")) {
            return Err(domain("The builder state is not an answer transcript."));
        }
        let same = match (document, fields.get("basis")) {
            (Value::Record(current), Some(Value::Record(basis))) => Rc::ptr_eq(current, basis),
            _ => false,
        };
        if !same {
            return output(
                state.clone(),
                None,
                Some("The document changed while the value was being built."),
                Value::None,
                None,
                &mut work,
            );
        }
        let target = text(fields, "target").map_err(|error| domain(error.message))?.to_string();
        let part = optional_text(fields, "part").map_err(|error| domain(error.message))?.map(str::to_string);
        let Some(Value::List(steps)) = fields.get("steps") else {
            return Err(domain("The builder state needs its answer transcript."));
        };
        let cached = {
            let cached = cache.borrow();
            match state {
                Value::Record(key) if cached.state.upgrade().is_some_and(|at| Rc::ptr_eq(&at, key)) => cached
                    .cursor
                    .clone()
                    .zip(cached.view.clone())
                    .map(|(cursor, view)| (cursor, view, cached.history_cost)),
                _ => None,
            }
        };
        let (cursor, view, history) = if let Some((cursor, view, history)) = cached {
            work.charge(history)?;
            (cursor, view, history)
        } else {
            let (cursor, view, mut history) =
                begin(editor.clone(), &target, part.as_deref(), document_cost, &mut work)?;
            let mut cursor = cursor.map_err(|error| domain(error.message))?;
            let mut view = view.ok_or_else(|| domain("The native cursor has no view."))?;
            for step in steps.iter() {
                let before = work.total();
                work.validate(step)?;
                work.charge(document_cost)?;
                work.before_native(&cursor)?;
                cursor = cursor.step(step).map_err(|error| domain(error.message))?;
                view = measured_view(&cursor, &mut work)?;
                history = add_cost(history, work.total() - before)?;
            }
            (cursor, view, history)
        };
        (cursor, view, target, part, steps.to_vec(), history)
    };
    if operation == "references" {
        let path = path(request_fields).map_err(|error| domain(error.message))?;
        work.charge(document_cost)?;
        work.before_native(&cursor)?;
        work.charge(path.len() as u64)?;
        let result = match cursor.references(&path) {
            Ok(browser) => {
                output(state.clone(), Some(&view), None, Value::None, Some(browser.state_value()), &mut work)
            }
            Err(error) => {
                output(state.clone(), Some(&view), Some(&error.message), Value::None, None, &mut work)
            }
        }?;
        remember(&cache, state, cursor, view, history_cost);
        return Ok(result);
    }
    if operation == "finish" {
        let expected = text(request_fields, "question-id").map_err(|error| domain(error.message))?;
        work.charge(document_cost)?;
        work.before_native(&cursor)?;
        let command = if expected != cursor.question_id().map_err(|error| domain(error.message))? {
            Err(refusal("The builder question changed before Finish."))
        } else {
            cursor.builder.finish_value(&cursor.editor)
        };
        let result = match command {
            Ok(command) => output(state.clone(), Some(&view), None, command, None, &mut work),
            Err(error) => {
                output(state.clone(), Some(&view), Some(&error.message), Value::None, None, &mut work)
            }
        }?;
        remember(&cache, state, cursor, view, history_cost);
        return Ok(result);
    }
    if operation != "start" {
        let before = work.total();
        work.charge(document_cost)?;
        work.before_native(&cursor)?;
        cursor = match cursor.step(request) {
            Ok(cursor) => cursor,
            Err(error) => {
                return output(
                    state.clone(),
                    Some(&view),
                    Some(&error.message),
                    Value::None,
                    None,
                    &mut work,
                );
            }
        };
        view = measured_view(&cursor, &mut work)?;
        history_cost = add_cost(history_cost, add_cost(request_cost, work.total() - before)?)?;
        limits::check_entries(steps.len().saturating_add(1))?;
        steps.push(request.clone());
    }
    let next = record(vec![
        ("basis", document.clone()),
        ("target", Value::text(&target)),
        ("part", part.as_deref().map_or(Value::None, Value::text)),
        ("steps", Value::list(steps)),
    ]);
    let result = output(next.clone(), Some(&view), None, Value::None, None, &mut work)?;
    remember(&cache, &next, cursor, view, history_cost);
    Ok(result)
}
