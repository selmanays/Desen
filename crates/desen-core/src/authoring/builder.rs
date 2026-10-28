//! The same immutable typed builder used by the human editor, scoped to one
//! owner and revision. Tokens bind answers to the exact question they read.

use crate::base::json::Json;
use crate::editor::{
    self, BuilderPick, BuilderQuestion, Editor, LineRef, ReferenceBrowser, ReferenceEntry, ReferenceOperand,
    ValueBuilder,
};
use crate::syntax;
use crate::value::Value;

use super::Session;
use super::wire::{self, Error, Result, object, text};

pub(super) struct State {
    token: String,
    revision: u64,
    editor: Editor,
    builder: ValueBuilder,
    navigation: Option<Navigation>,
}

#[derive(Clone)]
enum Navigation {
    Browse(ReferenceBrowser),
    Operand(ReferenceOperand),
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
        let operand = state.operand();
        let question = state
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
        if let Some(operand) = operand {
            let next = if matches!(choice.pick, BuilderPick::Input(_)) {
                let source = wire::required_text(request, "text")?;
                crate::eval::limits::check_text(source).map_err(Error::eval)?;
                operand.enter(choice, source)
            } else {
                if request.get("text").is_some() {
                    return Err(Error::new("invalid-request", "Only a literal input choice accepts text."));
                }
                operand.choose(choice)
            }
            .map_err(Error::rejection)?;
            let navigation = completed_operand(next)?;
            return self.install_state(state.editor.clone(), state.builder.clone(), Some(navigation));
        }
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

    pub(super) fn builder_references(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let state = self.builder_state(request)?;
        let browser = state.references(request)?;
        let mut fields =
            vec![("builder", text(&state.token)), ("target", text(&state.builder.target().identity()))];
        fields.extend(browser_fields(&browser, wire::required(request, "path")?.clone()));
        Ok(object(fields))
    }

    pub(super) fn builder_use_reference(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let state = self.builder_state(request)?;
        let builder = state.references(request)?.use_current().map_err(Error::rejection)?;
        if let Some(operand) = ReferenceOperand::resume(builder.clone()) {
            let navigation = completed_operand(operand)?;
            return self.install_state(state.editor.clone(), state.builder.clone(), Some(navigation));
        }
        self.install_builder(state.editor.clone(), builder)
    }

    pub(super) fn builder_reference_operation(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let state = self.builder_state(request)?;
        let browser = state.references(request)?;
        let id = wire::required_text(request, "operation")?;
        let operation = browser
            .operations()
            .iter()
            .enumerate()
            .find(|(index, _)| index.to_string() == id)
            .map(|(_, operation)| operation)
            .ok_or_else(|| Error::new("invalid-input", "The operation is not offered by this reference."))?;
        let operand = browser.begin(operation).map_err(Error::rejection)?;
        let navigation = completed_operand(operand)?;
        self.install_state(state.editor.clone(), state.builder.clone(), Some(navigation))
    }

    pub(super) fn builder_reference_back(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let state = self.builder_state(request)?;
        if matches!(wire::required(request, "path")?, Json::Array(path) if path.is_empty())
            && let Some(Navigation::Operand(operand)) = &state.navigation
        {
            let browser = operand.back().map_err(Error::rejection)?;
            return self.install_state(
                state.editor.clone(),
                state.builder.clone(),
                Some(Navigation::Browse(browser)),
            );
        }
        let browser = state.references(request)?;
        let parent = browser
            .parent()
            .ok_or_else(|| Error::new("reference-root", "This browser is already at its root."))?;
        self.install_state(state.editor.clone(), state.builder.clone(), Some(Navigation::Browse(parent)))
    }

    pub(super) fn builder_reference_cancel(&mut self, request: &Json) -> Result<Json> {
        self.guard(request)?;
        let state = self.builder_state(request)?;
        self.install_builder(state.editor.clone(), state.builder.clone())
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
        self.install_state(editor, builder, None)
    }

    fn install_state(
        &mut self,
        editor: Editor,
        builder: ValueBuilder,
        navigation: Option<Navigation>,
    ) -> Result<Json> {
        let sequence = self.builder_sequence.checked_add(1).ok_or_else(|| {
            Error::new("revision-exhausted", "This session cannot start another builder question.")
        })?;
        let token = format!("b{sequence}");
        let state = State { token, revision: self.revision, editor, builder, navigation };
        let result = state.json()?;
        self.builder_sequence = sequence;
        self.builder = Some(state);
        Ok(result)
    }
}

fn reference_json(entry: &ReferenceEntry, id: Option<usize>) -> Json {
    let mut fields = vec![
        ("label", text(&entry.label)),
        ("type", text(&entry.ty.to_string())),
        ("writable", entry.writable.as_ref().map_or(Json::Null, |ty| text(&ty.to_string()))),
    ];
    if let Some(id) = id {
        fields.push(("id", text(&id.to_string())));
    }
    object(fields)
}

impl State {
    fn operand(&self) -> Option<ReferenceOperand> {
        match &self.navigation {
            Some(Navigation::Operand(operand)) => Some(operand.clone()),
            Some(Navigation::Browse(browser)) => browser.operand(),
            None => None,
        }
    }

    fn question(&self) -> Option<BuilderQuestion> {
        if let Some(operand) = self.operand() { operand.question() } else { self.builder.question() }
    }

    fn references(&self, request: &Json) -> Result<ReferenceBrowser> {
        let Json::Array(path) = wire::required(request, "path")? else {
            return Err(Error::new("invalid-input", "A reference path is an array of offered entry IDs."));
        };
        if path.len() > crate::syntax::lexer::MAX_NESTING {
            return Err(Error::new(
                "reference-depth",
                "The reference path exceeds the language's source nesting limit.",
            ));
        }
        let mut browser = match &self.navigation {
            Some(Navigation::Browse(browser)) => browser.clone(),
            Some(Navigation::Operand(operand)) => operand.references().map_err(Error::rejection)?,
            None => self.builder.references().map_err(Error::rejection)?,
        };
        for id in path {
            let Json::String(id) = id else {
                return Err(Error::new("invalid-input", "A reference entry ID must be text."));
            };
            let selected = browser
                .entries()
                .iter()
                .enumerate()
                .find(|(index, _)| index.to_string() == *id)
                .map(|(_, entry)| entry.clone())
                .ok_or_else(|| {
                    Error::new("invalid-input", "The reference ID is not in this browser step.")
                })?;
            browser = browser.open(&selected).map_err(Error::rejection)?;
        }
        Ok(browser)
    }

    fn json(&self) -> Result<Json> {
        let line = self.builder.target();
        let draft = syntax::format_value(&line.key, &self.builder.draft(), true)
            .ok_or_else(|| Error::new("unprintable-value", "The value draft has no source form."))?;
        let question = self.question().map_or(Json::Null, |question| {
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
        let navigation = match &self.navigation {
            None => Json::Null,
            Some(Navigation::Browse(browser)) => object(vec![
                ("kind", text("browse")),
                ("browser", object(browser_fields(browser, Json::Array(Vec::new())))),
            ]),
            Some(Navigation::Operand(operand)) => {
                let draft = operand.display_draft().map_err(Error::rejection)?;
                let source = syntax::format_value("value", &draft, true).ok_or_else(|| {
                    Error::new("unprintable-value", "The operand draft has no source form.")
                })?;
                object(vec![("kind", text("operand")), ("draft", object(vec![("$desen", text(&source))]))])
            }
        };
        Ok(object(vec![
            ("builder", text(&self.token)),
            ("target", text(&line.identity())),
            ("draft", object(vec![("$desen", text(&draft))])),
            ("question", question),
            ("navigation", navigation),
        ]))
    }
}

fn completed_operand(operand: ReferenceOperand) -> Result<Navigation> {
    if operand.question().is_some() {
        Ok(Navigation::Operand(operand))
    } else {
        operand.finish().map(Navigation::Browse).map_err(Error::rejection)
    }
}

fn browser_fields(browser: &ReferenceBrowser, path: Json) -> Vec<(&'static str, Json)> {
    vec![
        ("path", path),
        ("current", browser.current().map_or(Json::Null, |entry| reference_json(entry, None))),
        ("usable", Json::Bool(browser.usable())),
        ("parent", Json::Bool(browser.has_parent())),
        (
            "entries",
            Json::Array(
                browser
                    .entries()
                    .iter()
                    .enumerate()
                    .map(|(id, entry)| reference_json(entry, Some(id)))
                    .collect(),
            ),
        ),
        (
            "operations",
            Json::Array(
                browser
                    .operations()
                    .iter()
                    .enumerate()
                    .map(|(id, operation)| {
                        object(vec![
                            ("id", text(&id.to_string())),
                            ("label", text(&operation.label)),
                            ("kind", text(operation.kind())),
                            ("field", operation.field().map_or(Json::Null, text)),
                            ("tree", Json::Bool(operation.tree())),
                            ("expected", text(&operation.expected().to_string())),
                            (
                                "compared-with",
                                operation.compared_type().map_or(Json::Null, |ty| text(&ty.to_string())),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
    ]
}
