//! Declaration entries keep their real source shape and checker scope.

use super::declaration_types::TypePart;
use super::*;
use crate::syntax::node::DeclEntry;
use crate::types::lower::lower;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Local,
    Derived,
    Binding,
}

impl Kind {
    pub(super) fn of(key: &str) -> Option<Self> {
        match key {
            "state.local" => Some(Self::Local),
            "state.derived" => Some(Self::Derived),
            "data.binding" => Some(Self::Binding),
            _ => None,
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Local => "state",
            Self::Derived => "derived",
            Self::Binding => "source",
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
        }
    }

    fn complete(&self, kind: Kind) -> bool {
        self.name.is_some()
            && if kind == Kind::Binding {
                self.closed && self.arguments.iter().all(|(_, value)| value.complete())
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
            } else if self.omitted {
                None
            } else {
                Some(self.value.as_ref().map_or_else(hole, |value| value.value()))
            },
            key: None,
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
        let entries: Vec<_> = self.entries.iter().filter_map(|entry| entry.source(self.kind)).collect();
        if entries.is_empty() {
            Value::record(Default::default())
        } else {
            expr(Node::Declarations { entries })
        }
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
                    .map(|name| choice(&format!("${name}"), Pick::Field(name.to_string()))),
            );
            return choices;
        };
        let entry = &self.entries[index];
        if let Some(part) = &entry.type_part {
            return part.choices(draft, types);
        }
        if entry.name.is_none() {
            let name = self.fresh_name(draft);
            return vec![
                choice(&format!("${name}"), Pick::Name(name)),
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
            let mut choices = vec![choice("<inferred type>", Pick::Form(ValueForm::InferredType))];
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
                && let Some(Node::Declarations { entries }) = value.as_node()
            {
                self.entries = entries
                    .iter()
                    .map(|source| {
                        let mut entry = Entry::new();
                        entry.name = Some(source.name.clone());
                        entry.ty = source.ty.clone();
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
            if !crate::syntax::lexer::is_var_name(name) {
                return Err(refused());
            }
            entry.name = Some(name.as_str().into());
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
                    | ValueForm::TypeSymbols,
                ) => {
                    let mut part = TypePart::Hole;
                    part.apply(pick)?;
                    entry.type_part = Some(part);
                }
                Pick::Value(value) => {
                    if self.kind == Kind::Local && !crate::check::editor_local_type_allowed(types, value) {
                        return Err(refused());
                    }
                    let ty = lower(value, NameContext::Package).map_err(|_| refused())?;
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
            let ty =
                entry.ty.as_ref().and_then(|ty| lower(ty, NameContext::Package).ok()).ok_or_else(refused)?;
            match pick {
                Pick::Form(ValueForm::InitialValue) => {
                    entry.value = Some(Box::new(expression_hole(ty, false)))
                }
                Pick::Finish if self.kind == Kind::Local && assignable(&Type::None, &ty, types) => {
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

    fn fresh_name(&self, draft: &ValueDraft) -> String {
        let mut taken = crate::editor::tree::tree(&draft.state.baseline, &draft.state.line.thing)
            .map(crate::editor::names::var_names)
            .unwrap_or_default();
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
            if matches!(choice.pick, Pick::Input(_)) {
                continue;
            }
            if added && matches!(choice.pick, Pick::AddItem) {
                continue;
            }
            let mut next = declaration.clone();
            if next.apply(draft, types, &choice.pick).is_ok()
                && walk(
                    &next,
                    draft,
                    types,
                    scope,
                    seen,
                    added || matches!(choice.pick, Pick::AddItem),
                    accept,
                )
            {
                return true;
            }
        }
        false
    }
    walk(declaration, draft, types, scope, seen, false, accept)
}
