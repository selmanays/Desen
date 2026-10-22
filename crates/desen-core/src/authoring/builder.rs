//! The same immutable typed builder used by the human editor, scoped to one
//! owner and revision. Tokens bind answers to the exact question they read.

use crate::base::json::Json;
use crate::editor::{self, BuilderPick, Editor, LineRef, ValueBuilder};
use crate::syntax;
use crate::value::Value;

use super::Session;
use super::wire::{self, Error, Result, object, text};

pub(super) struct State {
    token: String,
    revision: u64,
    editor: Editor,
    builder: ValueBuilder,
}

impl Session {
    pub(super) fn builder_start(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let target = wire::required_text(request, "target")?;
        let line = LineRef::from_identity(target).ok_or_else(|| {
            Error::new("invalid-request", "The builder target must be a document line identity.")
        })?;
        let editor = self.current()?.editor()?;
        let builder = editor.value_builder(&line).map_err(Error::rejection)?;
        self.install_builder(editor, builder)
    }

    pub(super) fn builder_answer(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let state = self.builder_state(request)?;
        let question = state
            .builder
            .question()
            .ok_or_else(|| Error::new("builder-complete", "The builder is already complete."))?;
        let id = wire::required_text(request, "choice")?;
        let choice = question
            .choices
            .iter()
            .enumerate()
            .find(|(index, _)| index.to_string() == id)
            .map(|(_, choice)| choice)
            .ok_or_else(|| Error::new("invalid-input", "The choice is not in this builder question."))?;
        let builder = if matches!(choice.pick, BuilderPick::Input(_)) {
            let source = wire::required_text(request, "text")?;
            crate::eval::limits::check_text(source).map_err(Error::eval)?;
            state.builder.enter(choice, source)
        } else {
            if request.get("text").is_some() {
                return Err(Error::new("invalid-request", "Only a literal input choice accepts text."));
            }
            state.builder.choose(choice)
        }
        .map_err(Error::rejection)?;
        self.install_builder(state.editor.clone(), builder)
    }

    pub(super) fn builder_finish(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let state = self.builder_state(request)?;
        let command = state.builder.finish(&state.editor).map_err(Error::rejection)?;
        let command = editor::command_value(&command);
        let current = self.current()?;
        let page = current.page.as_deref().map(Value::text);
        let selection = current.selection.as_deref().map(Value::text);
        let candidate =
            current.run_commands(&Value::list(vec![command]), true, selection.as_ref(), page.as_ref())?;
        self.preview_candidate(candidate)
    }

    fn builder_state(&self, request: &Json) -> Result<&State> {
        let token = wire::required_text(request, "builder")?;
        self.builder
            .as_ref()
            .filter(|state| state.token == token && state.revision == self.revision)
            .ok_or_else(|| {
                Error::new("unknown-builder", "The builder is not this session's latest question.")
            })
    }

    fn install_builder(&mut self, editor: Editor, builder: ValueBuilder) -> Result<Json> {
        let sequence = self.builder_sequence.checked_add(1).ok_or_else(|| {
            Error::new("revision-exhausted", "This session cannot start another builder question.")
        })?;
        let token = format!("b{sequence}");
        let state = State { token, revision: self.revision, editor, builder };
        let result = state.json()?;
        self.builder_sequence = sequence;
        self.builder = Some(state);
        Ok(result)
    }
}

impl State {
    fn json(&self) -> Result<Json> {
        let line = self.builder.target();
        let draft = syntax::format_value(&line.key, &self.builder.draft(), true)
            .ok_or_else(|| Error::new("unprintable-value", "The value draft has no source form."))?;
        let question = self.builder.question().map_or(Json::Null, |question| {
            object(vec![
                ("expected", question.expected.as_ref().map_or(Json::Null, |ty| text(&ty.to_string()))),
                (
                    "choices",
                    Json::Array(
                        question
                            .choices
                            .iter()
                            .enumerate()
                            .map(|(index, choice)| {
                                let input = match choice.pick {
                                    BuilderPick::Input(kind) => text(kind.name()),
                                    _ => Json::Null,
                                };
                                object(vec![
                                    ("id", text(&index.to_string())),
                                    ("label", text(&choice.label)),
                                    ("input", input),
                                ])
                            })
                            .collect(),
                    ),
                ),
            ])
        });
        Ok(object(vec![
            ("builder", text(&self.token)),
            ("target", text(&line.identity())),
            ("draft", object(vec![("$desen", text(&draft))])),
            ("question", question),
        ]))
    }
}
