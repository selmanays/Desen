//! Handler key drafts share the value builder's typed expression parts.
//! Only the completed canonical key reaches a source line.

use super::*;
use crate::schema::{Class, SchemaEntry};

#[derive(Debug, Clone, PartialEq)]
pub struct KeyDraft(pub(super) ValueDraft);

impl KeyDraft {
    pub fn thing(&self) -> &super::super::ThingRef {
        &self.0.state.line.thing
    }
    pub fn handler(&self) -> &str {
        &self.0.state.line.key
    }
    pub fn value(&self) -> Value {
        self.0.value()
    }
    pub fn expected_type(&self) -> Option<&Type> {
        self.0.expected_type()
    }
    pub fn is_test(&self) -> bool {
        self.0.is_test()
    }
    pub fn is_complete(&self) -> bool {
        self.0.is_complete()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Key {
    handler: &'static SchemaEntry,
    target: Option<String>,
    event: Option<String>,
    changes: Option<bool>,
    arguments: Vec<Part>,
    closed: bool,
}

impl Key {
    fn new(handler: &'static SchemaEntry) -> Option<Self> {
        let mut key =
            Self { handler, target: None, event: None, changes: None, arguments: Vec::new(), closed: false };
        if handler.is_event() {
            key.filters(handler)?;
        } else if !matches!(
            handler.key,
            Some(
                ".<custom-event>"
                    | ".<event>"
                    | ".<thing>.<event>"
                    | "(<condition>[, changes])"
                    | "(<handle>)"
            )
        ) {
            return None;
        }
        Some(key)
    }

    fn filters(&mut self, entry: &'static SchemaEntry) -> Option<()> {
        let required = entry.arguments.iter().rposition(|arg| arg.required).map_or(0, |index| index + 1);
        self.arguments = entry.arguments[..required].iter().map(filter).collect::<Option<_>>()?;
        self.closed = required == entry.arguments.len();
        Some(())
    }

    fn event_entry(&self) -> Option<&'static SchemaEntry> {
        if self.handler.is_event() {
            Some(self.handler)
        } else {
            self.event.as_deref().and_then(crate::schema::entry)
        }
    }

    fn selected(&self) -> bool {
        match self.handler.key {
            None => true,
            Some(".<custom-event>" | ".<event>") => self.event.is_some(),
            Some(".<thing>.<event>") => self.target.is_some() && self.event.is_some(),
            Some("(<condition>[, changes])") => self.changes.is_some(),
            Some("(<handle>)") => !self.arguments.is_empty(),
            _ => false,
        }
    }

    pub fn complete(&self) -> bool {
        self.selected() && self.closed && self.arguments.iter().all(Part::complete)
    }
    pub fn question(&self) -> bool {
        !self.selected() || !self.closed && self.arguments.iter().all(Part::complete)
    }
    pub fn active(&self) -> Option<&Part> {
        self.arguments.iter().find_map(Part::active)
    }
    pub fn active_mut(&mut self) -> Option<&mut Part> {
        self.arguments.iter_mut().find_map(Part::active_mut)
    }
    pub fn arguments_mut(&mut self) -> &mut [Part] {
        &mut self.arguments
    }
    pub fn arguments(&self) -> &[Part] {
        &self.arguments
    }
    pub fn expression(&self) -> Value {
        self.arguments.first().map_or_else(hole, Part::value)
    }
    pub fn test(&self) -> bool {
        self.changes == Some(false)
    }
    pub fn value(&self) -> Value {
        record([
            (Rc::from("handler"), Value::text(self.handler.path)),
            (Rc::from("target"), self.target.as_deref().map_or(Value::None, Value::text)),
            (Rc::from("event"), self.event.as_deref().map_or(Value::None, Value::text)),
            (Rc::from("changes"), self.changes.map_or(Value::None, Value::Boolean)),
            (Rc::from("arguments"), Value::list(self.arguments.iter().map(Part::value).collect())),
            (Rc::from("closed"), Value::Boolean(self.closed)),
        ])
    }

    fn render(&self, arguments: &[Value]) -> Option<String> {
        if !self.selected() {
            return None;
        }
        let mut path = self.handler.path.to_string();
        if let Some(target) = &self.target {
            path.push('.');
            path.push_str(target);
        }
        if let Some(event) = &self.event {
            path.push('.');
            path.push_str(event);
        }
        let mut args = arguments.to_vec();
        if self.changes == Some(true) {
            args.push(Value::symbol("changes"));
        }
        if !args.is_empty() {
            let args = args
                .iter()
                .map(|value| crate::syntax::format_value("", value, true))
                .collect::<Option<Vec<_>>>()?;
            path.push('(');
            path.push_str(&args.join(", "));
            path.push(')');
        }
        crate::syntax::parse_key(&path).ok()
    }
}

fn filter(argument: &crate::schema::SchemaArgument) -> Option<Part> {
    Some(Part::Hole(Hole {
        ty: crate::check::editor_filter_type(argument)?,
        constant: true,
        test: false,
        whole: false,
        action_item: false,
        lvalue: false,
        scalar: true,
        write_rhs: false,
        hints: Vec::new(),
        functions: Vec::new(),
        record_only: false,
        input_formats: Vec::new(),
        result_hints: Vec::new(),
    }))
}

impl Editor {
    pub fn begin_key(&self, thing: &super::super::ThingRef, handler: &str) -> Result<KeyDraft, Rejection> {
        if super::super::tree::thing(self.document(), thing).is_none() {
            return Err(Rejection::new("The draft's thing does not exist."));
        }
        let entry = crate::schema::entry(handler)
            .filter(|entry| entry.class == Class::Handler)
            .ok_or_else(|| Rejection::new("Choose a handler path from the schema."))?;
        let root = Key::new(entry).ok_or_else(|| Rejection::new("The handler has no supported key form."))?;
        Ok(KeyDraft(ValueDraft {
            state: Rc::new(DraftState {
                line: LineRef::new(thing, handler),
                baseline: Rc::new(self.document().clone()),
                resources: self.resources.clone(),
                reads: Vec::new(),
                root_candidates: Vec::new(),
                root: Part::Key(Box::new(root)),
                key: true,
            }),
        }))
    }
    pub fn choose_key(&self, draft: &KeyDraft, pick: &Pick) -> Result<KeyDraft, Rejection> {
        self.choose_value(&draft.0, pick).map(KeyDraft)
    }
    pub fn complete_key_input(
        &self,
        draft: &KeyDraft,
        input: &Input,
        text: &str,
    ) -> Result<KeyDraft, Rejection> {
        self.complete_value_input(&draft.0, input, text).map(KeyDraft)
    }
    pub fn finish_key(&self, draft: &KeyDraft) -> Result<LineRef, Rejection> {
        self.check_draft(&draft.0)?;
        let Part::Key(key) = &draft.0.state.root else {
            return Err(Rejection::new("This is not a key draft."));
        };
        if !key.complete() {
            return Err(Rejection::new("Complete the key's selections and arguments first."));
        }
        let key = key
            .render(&key.arguments.iter().map(Part::value).collect::<Vec<_>>())
            .ok_or_else(|| Rejection::new("The key has no canonical form."))?;
        if !valid(self, &draft.0, &key) {
            return Err(Rejection::new("The completed key is not valid at its source thing."));
        }
        Ok(LineRef::new(draft.thing(), &key))
    }
}

pub(super) fn choices(draft: &ValueDraft, key: &Key, context: &EditorContext<'_>) -> Vec<Choice> {
    let identity = draft.state.line.thing.identity();
    let named = |name: String| Choice { label: name.clone(), pick: Pick::Name(name) };
    match key.handler.key {
        Some("(<handle>)") if !key.selected() => {
            crate::check::editor_reads_for(context, &identity, None, &EditorScope::default())
                .into_iter()
                .filter(|read| matches!(read.value.as_node(), Some(Node::Var { .. })))
                .map(|read| value_choice("", read.value))
                .collect()
        }
        Some("(<condition>[, changes])") if !key.selected() => {
            ["condition", "changes"].into_iter().map(|s| named(s.to_string())).collect()
        }
        Some(".<thing>.<event>") if key.target.is_none() => {
            crate::check::editor_key_names(context, &identity, None, true).into_iter().map(named).collect()
        }
        Some(".<custom-event>" | ".<event>" | ".<thing>.<event>") if key.event.is_none() => {
            let mut out: Vec<_> =
                crate::check::editor_key_names(context, &identity, key.target.as_deref(), false)
                    .into_iter()
                    .map(named)
                    .collect();
            if key.handler.key != Some(".<custom-event>") {
                out.extend(crate::schema::entries().iter().filter(|entry| entry.is_event()).map(|entry| {
                    Choice { label: entry.path.to_string(), pick: Pick::Handler(entry.path.to_string()) }
                }));
            }
            out
        }
        _ if !key.closed => vec![
            Choice { label: "add item".into(), pick: Pick::AddItem },
            Choice { label: "finish".into(), pick: Pick::Finish },
        ],
        _ => Vec::new(),
    }
}

pub(super) fn apply(key: &mut Key, pick: &Pick) -> Result<(), Rejection> {
    match (key.handler.key, pick) {
        (Some("(<handle>)"), Pick::Value(value)) if !key.selected() => {
            key.arguments = vec![Part::Value(value.clone())];
            key.closed = true;
        }
        (Some("(<condition>[, changes])"), Pick::Name(mode))
            if !key.selected() && matches!(&**mode, "condition" | "changes") =>
        {
            let changes = mode == "changes";
            key.changes = Some(changes);
            key.arguments = vec![Part::Hole(Hole {
                ty: Type::Any,
                constant: false,
                test: !changes,
                whole: false,
                action_item: false,
                lvalue: false,
                scalar: false,
                write_rhs: false,
                hints: Vec::new(),
                functions: Vec::new(),
                record_only: false,
                input_formats: Vec::new(),
                result_hints: Vec::new(),
            })];
            key.closed = true;
        }
        (Some(".<thing>.<event>"), Pick::Name(name)) if key.target.is_none() => {
            key.target = Some(name.clone())
        }
        (Some(".<custom-event>" | ".<event>" | ".<thing>.<event>"), Pick::Name(name))
            if key.event.is_none() =>
        {
            key.event = Some(name.clone());
            key.closed = true;
        }
        (Some(".<event>" | ".<thing>.<event>"), Pick::Handler(path)) if key.event.is_none() => {
            let entry = crate::schema::entry(path)
                .filter(|entry| entry.is_event())
                .ok_or_else(|| Rejection::new("Choose an ontology event."))?;
            key.event = Some(path.clone());
            key.filters(entry).ok_or_else(|| Rejection::new("The event filter has no type."))?;
        }
        (_, Pick::AddItem) if !key.closed => {
            let entry = key.event_entry().ok_or_else(|| Rejection::new("No event was selected."))?;
            let argument = entry
                .arguments
                .get(key.arguments.len())
                .and_then(filter)
                .ok_or_else(|| Rejection::new("There is no further filter argument."))?;
            key.arguments.push(argument);
            key.closed = key.arguments.len() == entry.arguments.len();
        }
        (_, Pick::Finish) if key.selected() => key.closed = true,
        _ => return Err(Rejection::new("The choice does not fill this key part.")),
    }
    Ok(())
}

pub(super) fn complete(
    draft: &ValueDraft,
    key: &Key,
    context: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    let origin = Part::Key(Box::new(key.clone()));
    if !key.selected() {
        return choices(draft, key, context).into_iter().any(|choice| {
            let mut next = key.clone();
            if apply(&mut next, &choice.pick).is_err() {
                return false;
            }
            let witness = witness_part(draft, &origin, Part::Key(Box::new(next.clone())));
            let mut scope = scope.clone();
            scope.key_argument = Some(next.test());
            complete(&witness, &next, context, &scope, seen, accept)
        });
    }
    if sequence_parts(
        draft,
        &origin,
        &key.arguments,
        false,
        &|arguments| {
            let mut next = key.clone();
            next.arguments = arguments;
            Part::Key(Box::new(next))
        },
        context,
        scope,
        seen,
        &mut Vec::new(),
        &mut |arguments| key.render(&arguments).is_some_and(|key| accept(Value::text(&key))),
    ) {
        return true;
    }
    if !key.closed {
        let mut next = key.clone();
        if apply(&mut next, &Pick::AddItem).is_ok() {
            let witness = witness_part(draft, &origin, Part::Key(Box::new(next.clone())));
            return complete(&witness, &next, context, scope, seen, accept);
        }
    }
    false
}

pub(super) fn valid(editor: &Editor, draft: &ValueDraft, key: &str) -> bool {
    let line = LineRef::new(&draft.state.line.thing, key);
    let command = Command::Set(line, Value::list(Vec::new()));
    let Ok(outcome) = editor.run(&command) else {
        return false;
    };
    let Some(document) = &outcome.document else {
        return false;
    };
    !super::super::validity::Errors::of(document)
        .list()
        .iter()
        .any(|d| super::super::validity::wrote(&outcome.written, d))
        && (document == editor.document() || editor.judge(&command).is_ok())
}

/// Whether a completed key draft renders a key that is valid at its thing.
pub(super) fn finished(editor: &Editor, draft: &ValueDraft) -> bool {
    let Part::Key(key) = &draft.state.root else { return false };
    key.complete()
        && key
            .render(&key.arguments.iter().map(Part::value).collect::<Vec<_>>())
            .is_some_and(|text| valid(editor, draft, &text))
}

pub(crate) fn options(editor: &Editor, draft: &KeyDraft) -> Vec<Choice> {
    super::options(editor, &draft.0)
}
pub(crate) fn available(editor: &Editor, thing: &super::super::ThingRef, handler: &str) -> bool {
    let Ok(draft) = editor.begin_key(thing, handler) else {
        return false;
    };
    crate::check::with_editor_context(editor.document(), |context| {
        #[cfg(test)]
        assert!(
            !has_completion(editor, &draft.0, context) || viable(editor, &draft.0, &draft.0, context),
            "the quick check hid a key handler that has a completion"
        );
        viable(editor, &draft.0, &draft.0, context)
    })
}
