//! Pure document functions exposing the editor's existing questions and drafts.
//! Draft records hold only the baseline, source and authored choices. Restoring
//! one replays those choices through the core; completion witnesses stay private.

use std::rc::Rc;

use super::{
    ActionForm, Choice, Command, CreateKind, Editor, KeyDraft, Level, LineRef, Page, Pick, Placement, Query,
    Rejection, Target, ThingRef, ValueDraft, ValueForm,
};
use crate::eval::package_map::{Unfit, written_value};
use crate::eval::{EvalError, EvalResult, diagnostic_value};
use crate::types::{Type, TypeName};
use crate::value::{Record, Value};

fn record(fields: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(key, value)| (Rc::from(key), value)).collect())
}

fn typed(value: &Value, name: &str) -> EvalResult<Rc<Record>> {
    let ty = Type::Named(TypeName::engine(name));
    match crate::eval::convert(value.clone(), &ty, &crate::check::engine_types()) {
        Ok(Value::Record(record)) => Ok(record),
        _ => Err(EvalError::new("R7006", format!("The value does not fit `desen::{name}`."))),
    }
}

fn text(record: &Record, key: &str) -> Option<String> {
    match record.get(key) {
        Some(Value::Text(text)) => Some(text.to_string()),
        _ => None,
    }
}

fn symbol(record: &Record, key: &str) -> Option<String> {
    match record.get(key) {
        Some(Value::Symbol(name)) => Some(name.to_string()),
        _ => None,
    }
}

fn need(record: &Record, key: &str) -> Result<String, Rejection> {
    text(record, key).ok_or_else(|| Rejection::new(format!("The question needs `{key}`.")))
}

fn editor(document: &Value, selection: Option<&Value>, page: Option<&Value>) -> EvalResult<Editor> {
    let written = written_value(document).map_err(|problem| match problem {
        Unfit::Unprintable => EvalError::new("R7005", "The document has no normal form (D6204)."),
        Unfit::Type(place) => {
            EvalError::new("R7006", format!("The document does not fit `desen::Package`: {place}."))
        }
    })?;
    let editor = Editor::with_resources(&written.package, &written.resources);
    let optional = |value: Option<&Value>| match value {
        None | Some(Value::None) => Ok(None),
        Some(Value::Text(text)) => Ok(Some(text.to_string())),
        _ => Err(EvalError::new("R7006", "Selection and page must be text or none.")),
    };
    let page = optional(page)?;
    let selection = optional(selection)?;
    Ok(super::run::selected(super::run::opened(editor, page.as_deref()), selection.as_deref()))
}

fn bytes(editor: &Editor) -> EvalResult<u64> {
    editor.canonical_bytes().ok_or_else(|| EvalError::new("R7005", "The document has no normal form."))
}

fn line(identity: &str) -> Result<LineRef, Rejection> {
    LineRef::from_identity(identity)
        .ok_or_else(|| Rejection::new("The target is not a source line identity."))
}

fn thing(identity: &str) -> Result<ThingRef, Rejection> {
    ThingRef::from_identity(identity)
        .ok_or_else(|| Rejection::new("The target is not a source thing identity."))
}

fn target(identity: &str) -> Result<Target, Rejection> {
    if let Some(page) = Page::from_file(identity) {
        return Ok(Target::Page(page));
    }
    thing(identity).map(Target::Thing)
}

fn level(value: &Value) -> Result<Level, Rejection> {
    let Value::Record(record) = value else {
        return Err(Rejection::new("The level needs a record."));
    };
    match symbol(record, "kind").as_deref() {
        Some("arguments") if matches!(record.get("path"), None | Some(Value::None)) => Ok(Level::Arguments),
        Some("property-path") => {
            let path = need(record, "path")?;
            if crate::schema::entry(&path).is_none() {
                return Err(Rejection::new("The level path is not in the schema."));
            }
            Ok(Level::Path(path))
        }
        _ => Err(Rejection::new("The level is not a property path or arguments.")),
    }
}

fn query(editor: &Editor, fields: &Record) -> Result<Query, Rejection> {
    let kind = symbol(fields, "kind");
    let used = match kind.as_deref() {
        Some("set-value" | "move-placement" | "rename-name" | "place-x" | "place-y") => Some("target"),
        Some("set-target") => Some("level"),
        Some("create-name") => Some("create"),
        Some("value-part" | "key-part") => Some("draft"),
        _ => None,
    };
    for field in ["target", "level", "create", "draft"] {
        if Some(field) != used && fields.get(field).is_some_and(|value| !value.is_none()) {
            return Err(Rejection::new(format!("This question does not use `{field}`.")));
        }
    }
    let target_text = || need(fields, "target");
    Ok(match kind.as_deref() {
        Some("command") => Query::Command,
        Some("open-page") => Query::OpenPage,
        Some("select-target") => Query::SelectTarget,
        Some("add-placement") => Query::AddPlacement,
        Some("set-target") => Query::SetTarget(match fields.get("level") {
            None | Some(Value::None) => None,
            Some(value) => Some(level(value)?),
        }),
        Some("set-value") => Query::SetValue(line(&target_text()?)?),
        Some("value-part") => {
            let value = fields.get("draft").ok_or_else(|| Rejection::new("The question needs a draft."))?;
            let fields = typed(value, "ValueDraft").map_err(|error| Rejection::new(error.message))?;
            Query::ValuePart(restore(editor, &fields)?)
        }
        Some("key-part") => {
            let value = fields.get("draft").ok_or_else(|| Rejection::new("The question needs a draft."))?;
            let fields = typed(value, "KeyDraft").map_err(|error| Rejection::new(error.message))?;
            Query::KeyPart(restore_key(editor, &fields)?)
        }
        Some("remove-target") => Query::RemoveTarget,
        Some("move-target") => Query::MoveTarget,
        Some("move-placement") => Query::MovePlacement(thing(&target_text()?)?),
        Some("delete-target") => Query::DeleteTarget,
        Some("rename-target") => Query::RenameTarget,
        Some("rename-name") => Query::RenameName(target(&target_text()?)?),
        Some("create-kind") => Query::CreateKind,
        Some("create-name") => Query::CreateName(match symbol(fields, "create").as_deref() {
            Some("page") => CreateKind::Page,
            Some("template") => CreateKind::Template,
            _ => return Err(Rejection::new("The question needs a create kind.")),
        }),
        Some("place-target") => Query::PlaceTarget,
        Some("place-x") => Query::PlaceX(thing(&target_text()?)?),
        Some("place-y") => Query::PlaceY(thing(&target_text()?)?),
        Some("set-entry-target") => Query::SetEntryTarget,
        _ => return Err(Rejection::new("The query kind is not supported.")),
    })
}

fn level_value(level: &Level) -> Value {
    let (kind, path) = match level {
        Level::Arguments => ("arguments", Value::None),
        Level::Path(path) => ("property-path", Value::text(path)),
    };
    record([("kind", Value::symbol(kind)), ("path", path)])
}

fn placement_value(placement: &Placement) -> Value {
    let (at, target) = match placement {
        Placement::Area(page) => ("area", page.file()),
        Placement::Inside(thing) => ("inside", thing.identity()),
        Placement::Before(thing) => ("before", thing.identity()),
        Placement::After(thing) => ("after", thing.identity()),
    };
    record([("at", Value::symbol(at)), ("target", Value::text(&target))])
}

fn choice_value(choice: &Choice) -> Value {
    let mut target = Value::None;
    let mut placement = Value::None;
    let mut level = Value::None;
    let mut value = Value::None;
    let mut form = Value::None;
    let mut input = Value::None;
    let mut name = Value::None;
    let mut create = Value::None;
    let mut command = Value::None;
    let kind = match &choice.pick {
        Pick::Command(kind) => {
            command = Value::symbol(kind.label());
            "command"
        }
        Pick::Page(page) => {
            target = Value::text(&page.file());
            "page"
        }
        Pick::Selection(thing) => {
            target = thing.as_ref().map_or(Value::None, |t| Value::text(&t.identity()));
            "selection"
        }
        Pick::Placement(p) => {
            placement = placement_value(p);
            "placement"
        }
        Pick::Level(l) => {
            level = level_value(l);
            "level"
        }
        Pick::Line(line) => {
            target = Value::text(&line.identity());
            "line"
        }
        Pick::Handler(handler) => {
            name = Value::text(handler);
            "handler"
        }
        Pick::Value(v) => {
            value = v.clone();
            "value"
        }
        Pick::Call(callable) => match callable {
            super::Callable::Function(function) => {
                name = Value::text(function);
                "function"
            }
            super::Callable::Read(v) => {
                value = v.clone();
                "call-read"
            }
        },
        Pick::ContractAction(action) => {
            name = Value::text(action);
            "contract-action"
        }
        Pick::Read(v) => {
            value = v.clone();
            "read"
        }
        Pick::Form(f) => {
            form = record([(
                "kind",
                Value::text(match f {
                    ValueForm::Symbol => "symbol",
                    ValueForm::TypeOptional => "type-optional",
                    ValueForm::TypeBind => "type-bind",
                    ValueForm::TypeList => "type-list",
                    ValueForm::TypeMap => "type-map",
                    ValueForm::TypeRecord => "type-record",
                    ValueForm::TypeSymbols => "type-symbols",
                    ValueForm::Declarations => "declarations",
                    ValueForm::InferredType => "inferred-type",
                    ValueForm::InitialValue => "initial-value",
                    ValueForm::Repeat => "repeat",
                    ValueForm::Index => "index",
                    ValueForm::Text => "text",
                    ValueForm::Read => "read",
                    ValueForm::ReadExpression => "read-expression",
                    ValueForm::Call => "call",
                    ValueForm::Lambda => "lambda",
                    ValueForm::IndexedLambda => "indexed-lambda",
                    ValueForm::Unary(operator) => match operator {
                        crate::syntax::node::UnaryOp::Minus => "unary-minus",
                        crate::syntax::node::UnaryOp::Not => "unary-not",
                    },
                    ValueForm::Binary(operator) => match operator {
                        crate::syntax::node::BinaryOp::Add => "binary-add",
                        crate::syntax::node::BinaryOp::Sub => "binary-subtract",
                        crate::syntax::node::BinaryOp::Mul => "binary-multiply",
                        crate::syntax::node::BinaryOp::Div => "binary-divide",
                        crate::syntax::node::BinaryOp::Eq => "binary-equal",
                        crate::syntax::node::BinaryOp::Ne => "binary-not-equal",
                        crate::syntax::node::BinaryOp::Lt => "binary-less",
                        crate::syntax::node::BinaryOp::Le => "binary-less-or-equal",
                        crate::syntax::node::BinaryOp::Gt => "binary-greater",
                        crate::syntax::node::BinaryOp::Ge => "binary-greater-or-equal",
                        crate::syntax::node::BinaryOp::In => "binary-in",
                        crate::syntax::node::BinaryOp::NotIn => "binary-not-in",
                        crate::syntax::node::BinaryOp::And => "binary-and",
                        crate::syntax::node::BinaryOp::Or => "binary-or",
                        crate::syntax::node::BinaryOp::Coalesce => "binary-coalesce",
                    },
                    ValueForm::Conditional => "conditional",
                    ValueForm::If => "if",
                    ValueForm::Match => "match",
                    ValueForm::TupleMatch => "tuple-match",
                    ValueForm::GuardMatch => "guard-match",
                    ValueForm::Invoke => "invoke",
                    ValueForm::Reload => "reload",
                    ValueForm::Let => "let",
                    ValueForm::Emit => "emit",
                    ValueForm::ThingId => "thing-id",
                    ValueForm::Pattern(super::MatchPatternForm::Alternatives) => "alternative-patterns",
                    ValueForm::Pattern(super::MatchPatternForm::Tuple) => "tuple-pattern",
                    ValueForm::List => "list",
                    ValueForm::Record => "record",
                    ValueForm::Action(ActionForm::Set) => "set",
                    ValueForm::Action(ActionForm::Toggle) => "toggle",
                    ValueForm::Action(ActionForm::Increment) => "increment",
                }),
            )]);
            "form"
        }
        Pick::Field(field) => {
            name = Value::text(field);
            "field"
        }
        Pick::AddItem => "add-item",
        Pick::Finish => "finish",
        Pick::Input(i) => {
            input = record([
                ("kind", Value::text(i.kind.name())),
                ("key", Value::text(&i.key)),
                ("range", i.range.map_or(Value::None, Value::text)),
            ]);
            "input"
        }
        Pick::Target(t) => {
            target = Value::text(&t.identity());
            "target"
        }
        Pick::Name(n) => {
            name = Value::text(n);
            "name"
        }
        Pick::Kind(k) => {
            create = Value::symbol(k.label());
            "create-kind"
        }
        Pick::Entry(n) => {
            target = n.as_ref().map_or(Value::None, |s| Value::text(s));
            "entry"
        }
    };
    record([
        ("label", Value::text(&choice.label)),
        ("kind", Value::symbol(kind)),
        ("command", command),
        ("target", target),
        ("placement", placement),
        ("level", level),
        ("value", value),
        ("form", form),
        ("input", input),
        ("name", name),
        ("create", create),
    ])
}

fn offered(editor: &Editor, query: &Query, choice: &Value) -> Result<Pick, Rejection> {
    let choice = typed(choice, "EditorChoice").map_err(|error| Rejection::new(error.message))?;
    let choice = Value::Record(choice);
    editor
        .options(query)
        .into_iter()
        .find(|candidate| choice_value(candidate) == choice)
        .map(|candidate| candidate.pick)
        .ok_or_else(|| Rejection::new("The choice is not offered for this question."))
}

fn result_fields(field: &'static str, outcome: Result<Value, Rejection>, empty: Value) -> Record {
    let (value, refusal, diagnostics) = match outcome {
        Ok(value) => (value, Value::None, Value::list(Vec::new())),
        Err(rejection) => (
            empty,
            Value::text(&rejection.message),
            Value::list(rejection.diagnostics.iter().map(diagnostic_value).collect()),
        ),
    };
    [(field, value), ("refusal", refusal), ("diagnostics", diagnostics)]
        .into_iter()
        .map(|(key, value)| (Rc::from(key), value))
        .collect()
}

fn result(field: &'static str, outcome: Result<Value, Rejection>, empty: Value) -> Value {
    Value::record(result_fields(field, outcome, empty))
}

fn command_value(command: Command) -> Value {
    let (op, fields): (&str, Vec<(&'static str, Value)>) = match command {
        Command::Open(page) => ("open", vec![("target", Value::text(&page.file()))]),
        Command::Select(thing) => {
            ("select", vec![("target", thing.map_or(Value::None, |t| Value::text(&t.identity())))])
        }
        Command::Add(p) => ("add", vec![("placement", placement_value(&p))]),
        Command::Set(line, value) => {
            ("set", vec![("target", Value::text(&line.identity())), ("value", value)])
        }
        Command::Remove(line) => ("remove", vec![("target", Value::text(&line.identity()))]),
        Command::Move(thing, p) => {
            ("move", vec![("target", Value::text(&thing.identity())), ("placement", placement_value(&p))])
        }
        Command::Delete(target) => ("delete", vec![("target", Value::text(&target.identity()))]),
        Command::Rename(target, name) => {
            ("rename", vec![("target", Value::text(&target.identity())), ("name", Value::text(&name))])
        }
        Command::Create(kind, name) => {
            ("create", vec![("kind", Value::symbol(kind.label())), ("name", Value::text(&name))])
        }
        Command::Place(thing, p) => (
            "place",
            vec![
                ("target", Value::text(&thing.identity())),
                ("x", Value::Number(p.x)),
                ("y", Value::Number(p.y)),
            ],
        ),
        Command::SetEntry(name) => {
            ("set-entry", vec![("target", name.map_or(Value::None, |s| Value::text(&s)))])
        }
    };
    record(std::iter::once(("op", Value::symbol(op))).chain(fields))
}

fn authored_step(
    editor: &Editor,
    draft: &ValueDraft,
    choice: &Value,
    input: Option<&str>,
) -> Result<ValueDraft, Rejection> {
    let pick = offered(editor, &Query::ValuePart(draft.clone()), choice)?;
    match (&pick, input) {
        (Pick::Input(kind), Some(text)) => editor.complete_value_input(draft, kind, text),
        (Pick::Input(_), None) => Err(Rejection::new("The literal input needs text.")),
        (_, Some(_)) => Err(Rejection::new("Only a literal input choice accepts text.")),
        (_, None) => editor.choose_value(draft, &pick),
    }
}

fn restore(editor: &Editor, fields: &Record) -> Result<ValueDraft, Rejection> {
    let baseline = fields.get("baseline").ok_or_else(|| Rejection::new("The draft needs its baseline."))?;
    let old = self::editor(baseline, None, None).map_err(|error| Rejection::new(error.message))?;
    if old.document() != editor.document() || old.resources != editor.resources {
        return Err(Rejection::new("The document changed; begin a new value draft."));
    }
    let mut draft = editor.begin_value(&line(&need(fields, "target")?)?)?;
    for step in steps(fields)? {
        let Value::Record(step) = step else {
            return Err(Rejection::new("A draft step needs a record."));
        };
        let choice = step.get("choice").ok_or_else(|| Rejection::new("A step needs a choice."))?;
        draft = authored_step(editor, &draft, choice, text(step, "input").as_deref())?;
    }
    if fields.get("source") != Some(&draft.value()) {
        return Err(Rejection::new("The draft source does not match its authored steps."));
    }
    Ok(draft)
}

fn draft_value(baseline: &Value, draft: &ValueDraft, steps: Value) -> Value {
    record([
        ("baseline", baseline.clone()),
        ("target", Value::text(&draft.line().identity())),
        ("source", draft.value()),
        ("steps", steps),
    ])
}

fn steps(fields: &Record) -> Result<&[Value], Rejection> {
    match fields.get("steps") {
        Some(Value::List(steps)) => Ok(steps),
        _ => Err(Rejection::new("The draft needs its steps.")),
    }
}

fn replay_bytes(editor: &Editor, fields: &Record) -> EvalResult<u64> {
    let count = steps(fields).map_err(|error| EvalError::new("R7006", error.message))?.len() as u64;
    Ok(bytes(editor)?.saturating_mul(count.saturating_add(1)))
}

fn query_bytes(editor: &Editor, fields: &Record) -> EvalResult<u64> {
    match fields.get("draft") {
        Some(Value::Record(draft)) => replay_bytes(editor, draft),
        _ => bytes(editor),
    }
}

pub fn editor_options(
    document: &Value,
    value: &Value,
    selection: Option<&Value>,
    page: Option<&Value>,
) -> EvalResult<(Value, u64)> {
    let editor = editor(document, selection, page)?;
    let fields = typed(value, "EditorQuery")?;
    let cost = query_bytes(&editor, &fields)?;
    let choices =
        query(&editor, &fields).map(|q| Value::list(editor.options(&q).iter().map(choice_value).collect()));
    Ok((result("choices", choices, Value::list(Vec::new())), cost))
}

pub fn complete_editor_input(
    document: &Value,
    value: &Value,
    choice: &Value,
    input: &str,
    selection: Option<&Value>,
    page: Option<&Value>,
) -> EvalResult<(Value, u64)> {
    let editor = editor(document, selection, page)?;
    let fields = typed(value, "EditorQuery")?;
    let choice = Value::Record(typed(choice, "EditorChoice")?);
    let command = query(&editor, &fields)
        .and_then(|q| match offered(&editor, &q, &choice)? {
            Pick::Input(input_kind) => editor.complete(&q, &input_kind, input),
            _ => Err(Rejection::new("Only an offered literal input accepts text.")),
        })
        .map(command_value);
    Ok((result("command", command, Value::None), query_bytes(&editor, &fields)?))
}

pub fn begin_value(document: &Value, target: &str) -> EvalResult<(Value, u64)> {
    let editor = editor(document, None, None)?;
    let draft = line(target)
        .and_then(|line| editor.begin_value(&line))
        .map(|draft| draft_value(document, &draft, Value::list(Vec::new())));
    Ok((result("draft", draft, Value::None), bytes(&editor)?))
}

pub fn value_options(document: &Value, value: &Value) -> EvalResult<(Value, u64)> {
    let editor = editor(document, None, None)?;
    let fields = typed(value, "ValueDraft")?;
    let restored = restore(&editor, &fields);
    let expected = restored
        .as_ref()
        .ok()
        .and_then(ValueDraft::expected_type)
        .map_or(Value::None, |ty| Value::text(&ty.to_string()));
    let test = restored.as_ref().is_ok_and(ValueDraft::is_test);
    let complete = restored.as_ref().is_ok_and(ValueDraft::is_complete);
    let choices = restored.map(|draft| {
        Value::list(editor.options(&Query::ValuePart(draft)).iter().map(choice_value).collect())
    });
    let mut out = result_fields("choices", choices, Value::list(Vec::new()));
    out.insert(Rc::from("expected"), expected);
    out.insert(Rc::from("test"), Value::Boolean(test));
    out.insert(Rc::from("complete"), Value::Boolean(complete));
    Ok((Value::record(out), replay_bytes(&editor, &fields)?))
}

pub fn choose_value(
    document: &Value,
    value: &Value,
    choice: &Value,
    input: Option<&Value>,
) -> EvalResult<(Value, u64)> {
    let editor = editor(document, None, None)?;
    let fields = typed(value, "ValueDraft")?;
    let choice = Value::Record(typed(choice, "EditorChoice")?);
    let input = match input {
        None | Some(Value::None) => None,
        Some(Value::Text(input)) => Some(&**input),
        _ => return Err(EvalError::new("R7006", "The literal input needs text or none.")),
    };
    let next = restore(&editor, &fields)
        .and_then(|draft| authored_step(&editor, &draft, &choice, input))
        .and_then(|draft| {
            let mut steps = steps(&fields)?.to_vec();
            steps.push(record([
                ("choice", choice.clone()),
                ("input", input.map_or(Value::None, Value::text)),
            ]));
            Ok(draft_value(document, &draft, Value::list(steps)))
        });
    Ok((result("draft", next, Value::None), replay_bytes(&editor, &fields)?))
}

pub fn finish_value(document: &Value, value: &Value) -> EvalResult<(Value, u64)> {
    let editor = editor(document, None, None)?;
    let fields = typed(value, "ValueDraft")?;
    let command = restore(&editor, &fields).and_then(|draft| editor.finish_value(&draft)).map(command_value);
    Ok((result("command", command, Value::None), replay_bytes(&editor, &fields)?))
}

fn key_step(
    editor: &Editor,
    draft: &KeyDraft,
    choice: &Value,
    input: Option<&str>,
) -> Result<KeyDraft, Rejection> {
    let pick = offered(editor, &Query::KeyPart(draft.clone()), choice)?;
    match (&pick, input) {
        (Pick::Input(kind), Some(text)) => editor.complete_key_input(draft, kind, text),
        (Pick::Input(_), None) => Err(Rejection::new("The literal input needs text.")),
        (_, Some(_)) => Err(Rejection::new("Only a literal input choice accepts text.")),
        (_, None) => editor.choose_key(draft, &pick),
    }
}

fn restore_key(editor: &Editor, fields: &Record) -> Result<KeyDraft, Rejection> {
    let baseline = fields.get("baseline").ok_or_else(|| Rejection::new("The draft needs its baseline."))?;
    let old = self::editor(baseline, None, None).map_err(|error| Rejection::new(error.message))?;
    if old.document() != editor.document() || old.resources != editor.resources {
        return Err(Rejection::new("The document changed; begin a new key draft."));
    }
    let mut draft = editor.begin_key(&thing(&need(fields, "target")?)?, &need(fields, "handler")?)?;
    for step in steps(fields)? {
        let Value::Record(step) = step else {
            return Err(Rejection::new("A draft step needs a record."));
        };
        let choice = step.get("choice").ok_or_else(|| Rejection::new("A step needs a choice."))?;
        draft = key_step(editor, &draft, choice, text(step, "input").as_deref())?;
    }
    if fields.get("source") != Some(&draft.value()) {
        return Err(Rejection::new("The draft source does not match its authored steps."));
    }
    Ok(draft)
}

fn key_draft_value(baseline: &Value, draft: &KeyDraft, steps: Value) -> Value {
    record([
        ("baseline", baseline.clone()),
        ("target", Value::text(&draft.thing().identity())),
        ("handler", Value::text(draft.handler())),
        ("source", draft.value()),
        ("steps", steps),
    ])
}

pub fn begin_key(document: &Value, target: &str, handler: &str) -> EvalResult<(Value, u64)> {
    let editor = editor(document, None, None)?;
    let draft = thing(target)
        .and_then(|thing| editor.begin_key(&thing, handler))
        .map(|draft| key_draft_value(document, &draft, Value::list(Vec::new())));
    Ok((result("draft", draft, Value::None), bytes(&editor)?))
}

pub fn key_options(document: &Value, value: &Value) -> EvalResult<(Value, u64)> {
    let editor = editor(document, None, None)?;
    let fields = typed(value, "KeyDraft")?;
    let restored = restore_key(&editor, &fields);
    let expected = restored
        .as_ref()
        .ok()
        .and_then(KeyDraft::expected_type)
        .map_or(Value::None, |ty| Value::text(&ty.to_string()));
    let test = restored.as_ref().is_ok_and(KeyDraft::is_test);
    let complete = restored.as_ref().is_ok_and(KeyDraft::is_complete);
    let choices = restored
        .map(|draft| Value::list(editor.options(&Query::KeyPart(draft)).iter().map(choice_value).collect()));
    let mut out = result_fields("choices", choices, Value::list(Vec::new()));
    out.insert(Rc::from("expected"), expected);
    out.insert(Rc::from("test"), Value::Boolean(test));
    out.insert(Rc::from("complete"), Value::Boolean(complete));
    Ok((Value::record(out), replay_bytes(&editor, &fields)?))
}

pub fn choose_key(
    document: &Value,
    value: &Value,
    choice: &Value,
    input: Option<&Value>,
) -> EvalResult<(Value, u64)> {
    let editor = editor(document, None, None)?;
    let fields = typed(value, "KeyDraft")?;
    let choice = Value::Record(typed(choice, "EditorChoice")?);
    let input = match input {
        None | Some(Value::None) => None,
        Some(Value::Text(input)) => Some(&**input),
        _ => return Err(EvalError::new("R7006", "The literal input needs text or none.")),
    };
    let next = restore_key(&editor, &fields)
        .and_then(|draft| key_step(&editor, &draft, &choice, input))
        .and_then(|draft| {
            let mut steps = steps(&fields)?.to_vec();
            steps.push(record([
                ("choice", choice.clone()),
                ("input", input.map_or(Value::None, Value::text)),
            ]));
            Ok(key_draft_value(document, &draft, Value::list(steps)))
        });
    Ok((result("draft", next, Value::None), replay_bytes(&editor, &fields)?))
}

pub fn finish_key(document: &Value, value: &Value) -> EvalResult<(Value, u64)> {
    let editor = editor(document, None, None)?;
    let fields = typed(value, "KeyDraft")?;
    let target = restore_key(&editor, &fields)
        .and_then(|draft| editor.finish_key(&draft))
        .map(|line| Value::text(&line.identity()));
    Ok((result("target", target, Value::None), replay_bytes(&editor, &fields)?))
}
