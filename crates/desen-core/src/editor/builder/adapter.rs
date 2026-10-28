//! Native value views for language/SDK hosts. A view is not a second draft
//! model: answers operate on the same immutable builder and reference frames.

use super::{
    BuilderChoice, BuilderPick, BuilderQuestion, ReferenceBrowser, ReferenceOperand, Rejection, ValueBuilder,
};
use crate::editor::Editor;
use crate::value::{Record, Value};

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(name, value)| (name.into(), value)).collect::<Record>())
}

pub(super) fn question(question: Option<BuilderQuestion>) -> Value {
    question.map_or(Value::None, |question| {
        record(vec![
            ("expected", question.expected.as_ref().map_or(Value::None, |ty| Value::text(&ty.to_string()))),
            (
                "choices",
                Value::list(
                    question
                        .choices
                        .iter()
                        .enumerate()
                        .map(|(index, choice)| {
                            let input = match &choice.pick {
                                BuilderPick::Input(kind) => Value::text(kind.name()),
                                _ => Value::None,
                            };
                            record(vec![
                                ("id", Value::text(&index.to_string())),
                                ("label", Value::text(&choice.label)),
                                ("input", input),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    })
}

fn choice<'a, 'b>(
    choices: &'a [BuilderChoice],
    answer: &'b Value,
) -> Result<(&'a BuilderChoice, Option<&'b str>), Rejection> {
    let Value::Record(fields) = answer else { return Err(Rejection::new("An answer is a choice record.")) };
    if fields.iter().any(|(name, _)| !matches!(&**name, "choice" | "text")) {
        return Err(Rejection::new("An answer contains only choice and optional literal text."));
    }
    let Some(Value::Text(id)) = fields.get("choice") else {
        return Err(Rejection::new("Choose an offered ID."));
    };
    let selected = choices
        .iter()
        .enumerate()
        .find(|(index, _)| index.to_string() == **id)
        .map(|(_, choice)| choice)
        .ok_or_else(|| Rejection::new("This choice is not in the current question."))?;
    let text = match fields.get("text") {
        None | Some(Value::None) => None,
        Some(Value::Text(text)) => Some(&**text),
        _ => return Err(Rejection::new("Literal input is text.")),
    };
    Ok((selected, text))
}

fn answer(
    builder: &ValueBuilder,
    value: &Value,
    guard: &mut dyn FnMut(&ValueBuilder) -> Result<(), Rejection>,
) -> Result<ValueBuilder, Rejection> {
    let question = builder.question().ok_or_else(|| Rejection::new("The builder is already complete."))?;
    let (choice, text) = choice(&question.choices, value)?;
    if matches!(choice.pick, BuilderPick::Input(_)) {
        let text = text.ok_or_else(|| Rejection::new("A literal input needs text."))?;
        crate::eval::limits::check_text(text).map_err(|error| Rejection::new(error.message))?;
        builder.enter_with(choice, text, guard)
    } else if text.is_some() {
        Err(Rejection::new("Only literal input choices accept text."))
    } else {
        builder.choose_with(choice, guard)
    }
}

impl ValueBuilder {
    /// An ordinary value view for an existing host-owned native builder. The
    /// caller retains this builder, not a source string or reconstructed AST.
    pub fn state_value(&self) -> Result<Value, Rejection> {
        let source = self.formatted_draft().ok_or_else(|| Rejection::new("The draft has no source form."))?;
        Ok(self.state_value_with_source(&source, question(self.question())))
    }

    pub(super) fn state_value_with_source(&self, source: &str, question: Value) -> Value {
        record(vec![
            ("target", Value::text(&self.target().identity())),
            ("type", Value::Boolean(self.target().is_type())),
            ("draft", self.draft()),
            ("source", Value::text(source)),
            ("question", question),
        ])
    }

    pub fn answer_value(&self, value: &Value) -> Result<Self, Rejection> {
        answer(self, value, &mut |_| Ok(()))
    }

    pub(super) fn answer_value_with(
        &self,
        value: &Value,
        guard: &mut dyn FnMut(&Self) -> Result<(), Rejection>,
    ) -> Result<Self, Rejection> {
        answer(self, value, guard)
    }

    /// Produces the native command for run-command/run-commands. It checks the
    /// real immutable document owner and every authored hole through finish.
    pub fn finish_value(&self, editor: &Editor) -> Result<Value, Rejection> {
        self.finish(editor).map(|command| crate::editor::command_value(&command))
    }
}

fn reference(entry: &super::ReferenceEntry, id: Option<usize>) -> Value {
    let mut fields = vec![
        ("label", Value::text(&entry.label)),
        ("type", Value::text(&entry.ty.to_string())),
        ("writable", entry.writable.as_ref().map_or(Value::None, |ty| Value::text(&ty.to_string()))),
    ];
    if let Some(id) = id {
        fields.push(("id", Value::text(&id.to_string())));
    }
    record(fields)
}

impl ReferenceBrowser {
    pub fn state_value(&self) -> Value {
        record(vec![
            ("current", self.current().map_or(Value::None, |entry| reference(entry, None))),
            (
                "entries",
                Value::list(
                    self.entries().iter().enumerate().map(|(id, entry)| reference(entry, Some(id))).collect(),
                ),
            ),
            ("usable", Value::Boolean(self.usable())),
            ("back", Value::Boolean(self.has_parent())),
            (
                "operations",
                Value::list(
                    self.operations()
                        .iter()
                        .enumerate()
                        .map(|(id, operation)| {
                            record(vec![
                                ("id", Value::text(&id.to_string())),
                                ("label", Value::text(&operation.label)),
                                ("kind", Value::text(operation.kind())),
                                ("expected", Value::text(&operation.expected().to_string())),
                                (
                                    "compared-with",
                                    operation
                                        .compared_type()
                                        .map_or(Value::None, |ty| Value::text(&ty.to_string())),
                                ),
                                ("field", operation.field().map_or(Value::None, Value::text)),
                                ("tree", Value::Boolean(operation.tree())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }

    pub fn open_value(&self, id: &Value) -> Result<Self, Rejection> {
        let Value::Text(id) = id else { return Err(Rejection::new("Choose an offered reference ID.")) };
        let entry = self
            .entries()
            .iter()
            .enumerate()
            .find(|(index, _)| index.to_string() == **id)
            .map(|(_, entry)| entry)
            .ok_or_else(|| Rejection::new("This reference ID is not offered."))?;
        self.open(entry)
    }

    pub fn begin_value(&self, id: &Value) -> Result<ReferenceOperand, Rejection> {
        self.begin_value_with(id, &mut |_| Ok(()))
    }

    pub(super) fn begin_value_with(
        &self,
        id: &Value,
        guard: &mut dyn FnMut(&ValueBuilder) -> Result<(), Rejection>,
    ) -> Result<ReferenceOperand, Rejection> {
        let Value::Text(id) = id else { return Err(Rejection::new("Choose an offered operation ID.")) };
        let operation = self
            .operations()
            .iter()
            .enumerate()
            .find(|(index, _)| index.to_string() == **id)
            .map(|(_, operation)| operation)
            .ok_or_else(|| Rejection::new("This operation ID is not offered."))?;
        self.begin_with(operation, guard)
    }
}

impl ReferenceOperand {
    pub fn state_value(&self) -> Result<Value, Rejection> {
        Ok(record(vec![("draft", self.display_draft()?), ("question", question(self.question()))]))
    }

    pub fn answer_value(&self, value: &Value) -> Result<Self, Rejection> {
        self.answer_value_with(value, &mut |_| Ok(()))
    }

    pub(super) fn answer_value_with(
        &self,
        value: &Value,
        guard: &mut dyn FnMut(&ValueBuilder) -> Result<(), Rejection>,
    ) -> Result<Self, Rejection> {
        self.answer_with(value, guard)
    }
}
