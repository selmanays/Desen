//! Declaration entries keep their real source shape and checker scope.

use super::declaration_types::TypePart;
use super::*;
use crate::syntax::node::{DeclEntry, EventDecl};
use crate::types::lower::lower;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Local,
    Derived,
    Binding,
    Parameter,
    Persistence,
    Event,
}

impl Kind {
    pub(super) fn of(key: &str) -> Option<Self> {
        match key {
            "state.local" => Some(Self::Local),
            "state.derived" => Some(Self::Derived),
            "data.binding" => Some(Self::Binding),
            "structure.parameters" => Some(Self::Parameter),
            "state.persistence" => Some(Self::Persistence),
            "events.custom" => Some(Self::Event),
            _ => None,
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Local => "state",
            Self::Derived => "derived",
            Self::Binding => "source",
            Self::Parameter => "param",
            Self::Persistence => "",
            Self::Event => "event-",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    name: Option<Rc<str>>,
    ty: Option<Value>,
    type_part: Option<TypePart>,
    compact_type: Option<Type>,
    typed: bool,
    value: Option<Box<Part>>,
    omitted: bool,
    member: Option<Rc<str>>,
    arguments: Vec<(Rc<str>, Part)>,
    closed: bool,
    key: Option<Rc<str>>,
}

impl Entry {
    fn new() -> Self {
        Self {
            name: None,
            ty: None,
            type_part: None,
            compact_type: None,
            typed: false,
            value: None,
            omitted: false,
            member: None,
            arguments: Vec::new(),
            closed: false,
            key: None,
        }
    }

    fn complete(&self, kind: Kind) -> bool {
        self.name.is_some()
            && if kind == Kind::Binding {
                self.closed && self.arguments.iter().all(|(_, value)| value.complete())
            } else if kind == Kind::Persistence {
                self.key.is_some()
            } else if kind == Kind::Event {
                self.typed
            } else {
                self.typed && (self.omitted || self.value.as_ref().is_some_and(|value| value.complete()))
            }
    }

    fn source(&self, kind: Kind) -> Option<DeclEntry> {
        let compact = kind == Kind::Local
            && self.compact_type.as_ref().is_some_and(|ty| {
                self.value.as_ref().and_then(|part| crate::check::scalar_literal_type(&part.value())).as_ref()
                    == Some(ty)
            });
        Some(DeclEntry {
            name: self.name.clone()?,
            ty: if compact {
                None
            } else {
                self.type_part.as_ref().map(TypePart::value).or_else(|| self.ty.clone())
            },
            value: if kind == Kind::Binding {
                Some(self.member.as_ref().map_or_else(hole, |member| {
                    expr(Node::MemberCall {
                        member: member.clone(),
                        args: self
                            .arguments
                            .iter()
                            .map(|(name, value)| (name.clone(), value.value()))
                            .collect(),
                    })
                }))
            } else if self.omitted
                || kind == Kind::Persistence
                || kind == Kind::Parameter && self.value.is_none()
            {
                None
            } else {
                Some(self.value.as_ref().map_or_else(hole, |value| value.value()))
            },
            key: self.key.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Declarations {
    kind: Kind,
    started: bool,
    entries: Vec<Entry>,
    closed: bool,
}

impl Declarations {
    pub(super) fn new(kind: Kind) -> Self {
        Self { kind, started: false, entries: Vec::new(), closed: false }
    }

    pub(super) fn complete(&self) -> bool {
        self.started && self.closed && self.entries.iter().all(|entry| entry.complete(self.kind))
    }

    fn index(&self) -> Option<usize> {
        self.entries.iter().position(|entry| !entry.complete(self.kind))
    }

    pub(super) fn expression(&self) -> Option<&Part> {
        let entry = self.entries.get(self.index()?)?;
        if self.kind == Kind::Binding {
            entry.arguments.iter().find(|(_, part)| !part.complete()).map(|(_, part)| part)
        } else {
            entry.value.as_deref().filter(|part| !part.complete())
        }
    }

    pub(super) fn expression_mut(&mut self) -> Option<&mut Part> {
        let index = self.index()?;
        let entry = self.entries.get_mut(index)?;
        if self.kind == Kind::Binding {
            entry.arguments.iter_mut().find(|(_, part)| !part.complete()).map(|(_, part)| part)
        } else {
            entry.value.as_deref_mut().filter(|part| !part.complete())
        }
    }

    pub(super) fn value(&self) -> Value {
        if !self.started {
            return hole();
        }
        if self.kind == Kind::Event {
            let entries = self
                .entries
                .iter()
                .filter_map(|entry| {
                    Some(EventDecl {
                        name: entry.name.clone()?,
                        payload: if entry.omitted {
                            None
                        } else {
                            Some(
                                entry
                                    .type_part
                                    .as_ref()
                                    .map(TypePart::value)
                                    .or_else(|| entry.ty.clone())
                                    .unwrap_or_else(hole),
                            )
                        },
                    })
                })
                .collect();
            return expr(Node::EventDeclarations { entries });
        }
        let entries: Vec<_> = self.entries.iter().filter_map(|entry| entry.source(self.kind)).collect();
        if entries.is_empty() {
            Value::record(Default::default())
        } else {
            expr(Node::Declarations { entries })
        }
    }

    /// The entries finished so far as a value of their own: whatever the
    /// open entry becomes, these stay in the list.
    pub(super) fn completed(&self) -> Option<Value> {
        let mut done = self.clone();
        done.entries.retain(|entry| entry.complete(self.kind));
        (self.started && !done.entries.is_empty()).then(|| done.value())
    }

    pub(super) fn scope(&self, draft: &ValueDraft, scope: &mut EditorScope) {
        let Some(index) = self.index() else { return };
        let mut edit = crate::editor::tree::Edit::new(&draft.state.baseline);
        if edit.run(&Command::Set(draft.state.line.clone(), self.value())).is_ok() {
            scope.document = Some(Rc::new(edit.document));
            scope.declaration = Some(crate::check::EditorDeclaration { index });
        }
    }

    pub(super) fn choices(&self, draft: &ValueDraft, types: &EditorContext<'_>) -> Vec<Choice> {
        let choice = |label: &str, pick| Choice { label: label.into(), pick };
        if !self.started {
            return vec![choice("<declarations>", Pick::Form(ValueForm::Declarations))];
        }
        let Some(index) = self.index() else {
            if self.closed {
                return Vec::new();
            }
            let mut choices = vec![choice("finish", Pick::Finish), choice("add entry", Pick::AddItem)];
            choices.extend(
                self.entries
                    .iter()
                    .filter_map(|entry| entry.name.as_ref())
                    .map(|name| choice(&self.name_label(name), Pick::Field(name.to_string()))),
            );
            return choices;
        };
        let entry = &self.entries[index];
        if let Some(part) = &entry.type_part {
            return part.choices(draft, types);
        }
        if entry.name.is_none() {
            if self.kind == Kind::Persistence {
                return local_names(draft)
                    .into_iter()
                    .filter(|name| !self.entries.iter().any(|entry| entry.name.as_deref() == Some(name)))
                    .map(|name| choice(&format!("${name}"), Pick::Name(name)))
                    .collect();
            }
            let name = self.fresh_name(draft);
            return vec![
                choice(&self.name_label(&name), Pick::Name(name)),
                choice(
                    "<name>",
                    Pick::Input(Input {
                        kind: super::super::InputKind::Name,
                        key: String::new(),
                        range: None,
                    }),
                ),
            ];
        }
        if self.kind == Kind::Persistence {
            let key = self.storage_key(draft, entry.name.as_deref().unwrap_or_default());
            return vec![
                value_choice("", Value::text(&key)),
                choice(
                    "<text>",
                    Pick::Input(Input {
                        kind: super::super::InputKind::Text,
                        key: String::new(),
                        range: None,
                    }),
                ),
            ];
        }
        if self.kind == Kind::Event {
            let mut choices = vec![choice("without payload", Pick::Finish)];
            choices.extend(super::declaration_types::atoms(draft, types).into_iter().filter(|choice| {
                let Pick::Value(value) = &choice.pick else { return false };
                lower(value, NameContext::Package).is_ok_and(|ty| {
                    !assignable(&Type::None, &ty, types)
                        && matches!(ty.non_optional_in(types), Some(Type::Record(_)))
                })
            }));
            choices.push(choice("<record type>", Pick::Form(ValueForm::TypeRecord)));
            return choices;
        }
        if self.kind == Kind::Binding {
            let contract = draft.state.baseline.contract.as_ref();
            if entry.member.is_none() {
                return contract
                    .into_iter()
                    .flat_map(|contract| &contract.data)
                    .map(|member| choice(&member.name, Pick::Name(member.name.clone())))
                    .collect();
            }
            let Some(member) = contract.and_then(|contract| {
                contract.data.iter().find(|member| Some(member.name.as_str()) == entry.member.as_deref())
            }) else {
                return Vec::new();
            };
            let mut choices: Vec<_> = member
                .params
                .iter()
                .filter(|param| !entry.arguments.iter().any(|(name, _)| name.as_ref() == param.name))
                .map(|param| choice(&param.name, Pick::Field(param.name.clone())))
                .collect();
            choices.push(choice("finish arguments", Pick::Finish));
            return choices;
        }
        if !entry.typed {
            let mut choices = if self.kind == Kind::Parameter {
                // A screen has no calling cell to bind (03 §4.3 item 2).
                if is_screen(draft) {
                    Vec::new()
                } else {
                    vec![choice("<bind type>", Pick::Form(ValueForm::TypeBind))]
                }
            } else {
                vec![choice("<inferred type>", Pick::Form(ValueForm::InferredType))]
            };
            choices.extend(TypePart::Hole.choices(draft, types));
            return choices;
        }
        vec![
            choice("without initializer", Pick::Finish),
            choice("<value>", Pick::Form(ValueForm::InitialValue)),
        ]
    }

    pub(super) fn apply(
        &mut self,
        draft: &ValueDraft,
        types: &EditorContext<'_>,
        pick: &Pick,
    ) -> Result<(), Rejection> {
        if !self.started && matches!(pick, Pick::Form(ValueForm::Declarations)) {
            self.started = true;
            if let Some(value) = crate::editor::tree::thing(&draft.state.baseline, &draft.state.line.thing)
                .and_then(|thing| thing.property(&draft.state.line.key))
                .map(|member| &member.value)
            {
                if let Some(Node::EventDeclarations { entries }) = value.as_node() {
                    self.entries = entries
                        .iter()
                        .map(|source| {
                            let mut entry = Entry::new();
                            entry.name = Some(source.name.clone());
                            entry.ty = source.payload.clone();
                            entry.typed = true;
                            entry.omitted = source.payload.is_none();
                            entry
                        })
                        .collect();
                } else if let Some(Node::Declarations { entries }) = value.as_node() {
                    self.entries = entries
                        .iter()
                        .map(|source| {
                            let mut entry = Entry::new();
                            entry.name = Some(source.name.clone());
                            entry.ty = source.ty.clone();
                            entry.key = source.key.clone();
                            entry.typed = true;
                            entry.omitted = source.value.is_none();
                            entry.value = source.value.clone().map(|value| Box::new(Part::Value(value)));
                            if let Some(Node::MemberCall { member, args }) =
                                source.value.as_ref().and_then(Value::as_node)
                            {
                                entry.member = Some(member.clone());
                                entry.arguments = args
                                    .iter()
                                    .map(|(name, value)| (name.clone(), Part::Value(value.clone())))
                                    .collect();
                                entry.closed = true;
                            }
                            entry
                        })
                        .collect();
                }
            }
            return Ok(());
        }
        let Some(index) = self.index() else {
            match pick {
                Pick::AddItem => self.entries.push(Entry::new()),
                Pick::Finish => self.closed = true,
                Pick::Field(name) => {
                    let entry = self
                        .entries
                        .iter_mut()
                        .find(|entry| entry.name.as_deref() == Some(name))
                        .ok_or_else(refused)?;
                    let old_name = entry.name.clone();
                    *entry = Entry::new();
                    entry.name = old_name;
                }
                _ => return Err(refused()),
            }
            return Ok(());
        };
        let entry = &mut self.entries[index];
        if let Some(part) = &mut entry.type_part {
            part.apply(pick)?;
            if part.complete() {
                let value = part.value();
                entry.type_part = None;
                self.apply(draft, types, &Pick::Value(value))?;
            }
            return Ok(());
        }
        if entry.name.is_none() {
            let Pick::Name(name) = pick else { return Err(refused()) };
            let valid = if self.kind == Kind::Event {
                crate::syntax::lexer::is_name(name)
            } else {
                crate::syntax::lexer::is_var_name(name)
            };
            // A new name repeats no other entry of the list; a variable name
            // repeats none of the definition subtree either (08 §8.7).
            let repeated = self
                .entries
                .iter()
                .enumerate()
                .any(|(other, entry)| other != index && entry.name.as_deref() == Some(name.as_str()))
                || !matches!(self.kind, Kind::Event | Kind::Persistence) && name_taken(draft, name);
            if !valid || repeated {
                return Err(refused());
            }
            let entry = &mut self.entries[index];
            entry.name = Some(name.as_str().into());
            return Ok(());
        }
        if self.kind == Kind::Persistence {
            let Pick::Value(Value::Text(key)) = pick else { return Err(refused()) };
            if self.keys_taken(draft, index).contains(&key.to_string()) {
                return Err(refused());
            }
            self.entries[index].key = Some(key.clone());
            return Ok(());
        }
        if self.kind == Kind::Event && matches!(pick, Pick::Finish) {
            entry.omitted = true;
            entry.typed = true;
            return Ok(());
        }
        if self.kind == Kind::Binding {
            match pick {
                Pick::Name(name) if entry.member.is_none() => entry.member = Some(name.as_str().into()),
                Pick::Field(name) => {
                    let param = draft
                        .state
                        .baseline
                        .contract
                        .as_ref()
                        .and_then(|contract| {
                            contract
                                .data
                                .iter()
                                .find(|member| Some(member.name.as_str()) == entry.member.as_deref())
                        })
                        .and_then(|member| member.params.iter().find(|param| param.name == *name))
                        .ok_or_else(refused)?;
                    let ty = lower(&param.ty, NameContext::Package).map_err(|_| refused())?;
                    entry.arguments.push((name.as_str().into(), expression_hole(Type::optional(ty), false)));
                }
                Pick::Finish => entry.closed = true,
                _ => return Err(refused()),
            }
            return Ok(());
        }
        if !entry.typed {
            match pick {
                Pick::Form(ValueForm::InferredType) => {
                    entry.typed = true;
                    entry.value = Some(Box::new(expression_hole(Type::Any, self.kind == Kind::Local)));
                }
                Pick::Form(
                    ValueForm::TypeOptional
                    | ValueForm::TypeList
                    | ValueForm::TypeMap
                    | ValueForm::TypeRecord
                    | ValueForm::TypeSymbols
                    | ValueForm::TypeBind,
                ) => {
                    let mut part = TypePart::Hole;
                    part.apply(pick)?;
                    entry.type_part = Some(part);
                }
                Pick::Value(value) => {
                    if self.kind == Kind::Local && !crate::check::editor_local_type_allowed(types, value) {
                        return Err(refused());
                    }
                    let ty = lower_param(value, NameContext::Package).map_err(|_| refused())?.ty;
                    entry.compact_type =
                        (!assignable(&Type::None, &ty, types)).then(|| ty.non_optional_in(types)).flatten();
                    entry.typed = true;
                    entry.ty = Some(value.clone());
                    if self.kind == Kind::Derived {
                        let ty = lower(value, NameContext::Package).map_err(|_| refused())?;
                        entry.value = Some(Box::new(expression_hole(ty, false)));
                    }
                }
                _ => return Err(refused()),
            }
        } else {
            let ty = entry
                .ty
                .as_ref()
                .and_then(|ty| lower_param(ty, NameContext::Package).ok())
                .map(|parameter| parameter.ty)
                .ok_or_else(refused)?;
            match pick {
                Pick::Form(ValueForm::InitialValue) => {
                    let mut part = expression_hole(ty, false);
                    if let Part::Hole(hole) = &mut part {
                        hole.constant = self.kind == Kind::Parameter;
                    }
                    entry.value = Some(Box::new(part));
                }
                Pick::Finish
                    if self.kind == Kind::Parameter
                        || self.kind == Kind::Local && assignable(&Type::None, &ty, types) =>
                {
                    entry.omitted = true
                }
                _ => return Err(refused()),
            }
        }
        Ok(())
    }

    pub(super) fn name_sample(&self, draft: &ValueDraft) -> Pick {
        Pick::Name(
            self.index()
                .and_then(|index| self.entries[index].type_part.as_ref())
                .map_or_else(|| self.fresh_name(draft), TypePart::fresh_name),
        )
    }

    pub(super) fn input_samples(&self, draft: &ValueDraft, input: &Input) -> Vec<Value> {
        if self.kind != Kind::Persistence || input.kind != super::super::InputKind::Text {
            return Vec::new();
        }
        let Some(name) = self.index().and_then(|index| self.entries[index].name.as_deref()) else {
            return Vec::new();
        };
        let mut values = vec![Value::text(&self.storage_key(draft, name))];
        for sample in facet::samples(input) {
            if let Value::Text(text) = sample {
                let value = Value::text(&self.storage_key(draft, &text));
                if !values.contains(&value) {
                    values.push(value);
                }
            }
        }
        values
    }

    fn name_label(&self, name: &str) -> String {
        if self.kind == Kind::Event { name.to_string() } else { format!("${name}") }
    }

    /// Persistence keys the package already uses (08: keys are unique): the
    /// other things' and the other entries of this list (all of them when
    /// `except` is none).
    fn keys_taken(&self, draft: &ValueDraft, except: usize) -> std::collections::BTreeSet<String> {
        let mut taken = self.stored_keys(draft);
        let own: std::collections::BTreeSet<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != except)
            .filter_map(|(_, entry)| entry.key.as_ref().map(ToString::to_string))
            .collect();
        taken.extend(own);
        taken
    }

    /// The keys of every other thing's `state.persistence`.
    fn stored_keys(&self, draft: &ValueDraft) -> std::collections::BTreeSet<String> {
        let target = crate::editor::tree::thing(&draft.state.baseline, &draft.state.line.thing);
        let mut taken = std::collections::BTreeSet::new();
        for (_, tree) in draft.state.baseline.source_trees() {
            for thing in &tree.things {
                if target.is_some_and(|target| std::ptr::eq(target, thing)) {
                    continue;
                }
                if let Some(Node::Declarations { entries }) =
                    thing.property("state.persistence").and_then(|member| member.value.as_node())
                {
                    taken.extend(
                        entries.iter().filter_map(|entry| entry.key.as_ref()).map(ToString::to_string),
                    );
                }
            }
        }
        taken
    }

    fn storage_key(&self, draft: &ValueDraft, name: &str) -> String {
        let mut taken = self.stored_keys(draft);
        taken.extend(self.entries.iter().filter_map(|entry| entry.key.as_ref()).map(ToString::to_string));
        if !taken.contains(name) {
            return name.to_string();
        }
        let mut suffix = 2;
        loop {
            let key = format!("{name}-{suffix}");
            if !taken.contains(&key) {
                return key;
            }
            suffix += 1;
        }
    }

    fn fresh_name(&self, draft: &ValueDraft) -> String {
        let mut taken = if self.kind == Kind::Event {
            std::collections::BTreeSet::new()
        } else {
            crate::editor::tree::tree(&draft.state.baseline, &draft.state.line.thing)
                .map(crate::editor::names::var_names)
                .unwrap_or_default()
        };
        taken.extend(self.entries.iter().filter_map(|entry| entry.name.as_ref()).map(ToString::to_string));
        {
            let mut n = 1;
            loop {
                let name = format!("{}{n}", self.kind.prefix());
                if !taken.contains(&name) {
                    break name;
                }
                n += 1;
            }
        }
    }
}

fn local_names(draft: &ValueDraft) -> Vec<String> {
    let Some(Node::Declarations { entries }) =
        crate::editor::tree::thing(&draft.state.baseline, &draft.state.line.thing)
            .and_then(|thing| thing.property("state.local"))
            .and_then(|member| member.value.as_node())
    else {
        return Vec::new();
    };
    entries.iter().map(|entry| entry.name.to_string()).collect()
}

/// Whether the line's thing is a screen: its `structure.screen` is `true`.
fn is_screen(draft: &ValueDraft) -> bool {
    crate::editor::tree::thing(&draft.state.baseline, &draft.state.line.thing)
        .and_then(|thing| thing.property("structure.screen"))
        .is_some_and(|member| member.value == Value::Boolean(true))
}

fn refused() -> Rejection {
    Rejection::new("This choice does not fit the declaration part.")
}

fn expression_hole(ty: Type, scalar: bool) -> Part {
    Part::Hole(Hole {
        ty,
        constant: false,
        test: false,
        whole: false,
        action_item: false,
        lvalue: false,
        scalar,
        write_rhs: false,
        hints: Vec::new(),
        functions: Vec::new(),
        record_only: false,
        input_formats: Vec::new(),
        result_hints: Vec::new(),
    })
}

pub(super) fn complete(
    declaration: &Declarations,
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    fn walk(
        declaration: &Declarations,
        draft: &ValueDraft,
        types: &EditorContext<'_>,
        scope: &EditorScope,
        seen: &mut Search,
        added: bool,
        accept: &mut dyn FnMut(Value) -> bool,
    ) -> bool {
        if declaration.complete() {
            return accept(declaration.value());
        }
        if declaration.started
            && declaration.index().is_none()
            && !locally_valid(&Editor::new(&draft.state.baseline), draft, &declaration.value())
        {
            return false;
        }
        if declaration.kind == Kind::Parameter && declaration.started && declaration.index().is_none() {
            // Adding another constant parameter cannot repair a closed
            // parameter's missing argument at an existing call site.
            // An unchanged prefix may still grow, so it is valid here.
            let editor = Editor::new(&draft.state.baseline);
            let command = Command::Set(draft.state.line.clone(), declaration.value());
            let unchanged = editor.run(&command).is_ok_and(|outcome| {
                outcome.document.as_ref().is_some_and(|document| *document == *draft.state.baseline)
            });
            if !unchanged && !editor.offered(&command) {
                return false;
            }
        }
        if declaration.kind == Kind::Parameter
            && let Some(index) = declaration.index()
            && (declaration.entries[index].ty.is_some() || declaration.entries[index].type_part.is_some())
        {
            // Type placement does not depend on the unfinished default.
            // Omit that slot only in this private type probe; the final
            // declaration still checks every authored default.
            let mut probe = declaration.clone();
            probe.entries[index].value = None;
            if Editor::new(&draft.state.baseline)
                .apply(&Command::Set(draft.state.line.clone(), probe.value()))
                .is_err()
            {
                return false;
            }
        }
        if let Some(index) = declaration.index()
            && let Some(part) = &declaration.entries[index].type_part
        {
            return part.completions(draft, types, &mut |value| {
                let mut next = declaration.clone();
                next.entries[index].type_part = None;
                next.apply(draft, types, &Pick::Value(value)).is_ok()
                    && walk(&next, draft, types, scope, &mut seen.fresh(), added, accept)
            });
        }
        if let Some(part) = declaration.expression() {
            let mut scope = scope.clone();
            declaration.scope(draft, &mut scope);
            let mut witness = draft.clone();
            Rc::make_mut(&mut witness.state).root = Part::Declarations(Box::new(declaration.clone()));
            let fresh = seen.fresh();
            return completions(&witness, part, types, &scope, seen, &mut |value| {
                let mut next = declaration.clone();
                let Some(expression) = next.expression_mut() else { return false };
                *expression = Part::Value(value);
                walk(&next, draft, types, &scope, &mut fresh.clone(), added, accept)
            });
        }
        for choice in declaration.choices(draft, types) {
            if matches!(choice.pick, Pick::Input(_) | Pick::Field(_)) && declaration.index().is_none() {
                continue;
            }
            if added && matches!(choice.pick, Pick::AddItem) {
                continue;
            }
            let picks = if let Pick::Input(input) = &choice.pick {
                declaration.input_samples(draft, input).into_iter().map(Pick::Value).collect()
            } else {
                vec![choice.pick]
            };
            for pick in picks {
                let mut next = declaration.clone();
                if next.apply(draft, types, &pick).is_ok()
                    && walk(&next, draft, types, scope, seen, added || matches!(pick, Pick::AddItem), accept)
                {
                    return true;
                }
            }
        }
        false
    }
    walk(declaration, draft, types, scope, seen, false, accept)
}
