//! Type syntax is selected in the draft; the ordinary declaration checker
//! decides whether the completed type and initializer fit their location.

use super::*;
use crate::types::lower::lower;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum TypePart {
    Hole,
    Value(Value),
    Wrap(ValueForm, Box<TypePart>),
    Record { fields: Vec<(Option<Rc<str>>, TypePart)>, closed: bool },
    Symbols { names: Vec<Rc<str>>, naming: bool, closed: bool },
}

impl TypePart {
    pub(super) fn complete(&self) -> bool {
        match self {
            Self::Hole => false,
            Self::Value(_) => true,
            Self::Wrap(_, part) => part.complete(),
            Self::Record { fields, closed } => {
                *closed && fields.iter().all(|(name, part)| name.is_some() && part.complete())
            }
            Self::Symbols { naming, closed, .. } => *closed && !naming,
        }
    }

    pub(super) fn value(&self) -> Value {
        match self {
            Self::Hole => hole(),
            Self::Value(value) => value.clone(),
            Self::Wrap(ValueForm::TypeOptional, part) => expr(Node::TOptional { ty: part.value() }),
            Self::Wrap(ValueForm::TypeBind, part) => expr(Node::TBind { ty: part.value() }),
            Self::Wrap(form, part) => expr(Node::TBuiltin {
                name: if *form == ValueForm::TypeList { "list" } else { "map" }.into(),
                args: vec![part.value()],
            }),
            Self::Record { fields, .. } => expr(Node::TRecord {
                fields: fields
                    .iter()
                    .filter_map(|(name, part)| Some((name.clone()?, part.value())))
                    .collect(),
            }),
            Self::Symbols { names, .. } => {
                let mut members: Vec<_> =
                    names.iter().map(|name| expr(Node::TSymbol { name: name.clone() })).collect();
                if members.len() == 1 { members.remove(0) } else { expr(Node::TUnion { members }) }
            }
        }
    }

    pub(super) fn choices(&self, draft: &ValueDraft, types: &EditorContext<'_>) -> Vec<Choice> {
        match self {
            Self::Hole => {
                let mut choices = atoms(draft, types);
                choices.extend(
                    [
                        ValueForm::TypeOptional,
                        ValueForm::TypeList,
                        ValueForm::TypeMap,
                        ValueForm::TypeRecord,
                        ValueForm::TypeSymbols,
                    ]
                    .map(|form| choice(form.label(), Pick::Form(form))),
                );
                choices
            }
            Self::Wrap(_, part) => part.choices(draft, types),
            Self::Record { fields, closed: false } => {
                if let Some((name, part)) =
                    fields.iter().find(|(name, part)| name.is_none() || !part.complete())
                {
                    return if name.is_none() {
                        name_choices(&self.fresh_name())
                    } else {
                        part.choices(draft, types)
                    };
                }
                vec![choice("finish type", Pick::Finish), choice("add field", Pick::AddItem)]
            }
            Self::Symbols { naming, closed: false, .. } => {
                if *naming {
                    name_choices(&self.fresh_name())
                } else {
                    vec![choice("finish type", Pick::Finish), choice("add symbol", Pick::AddItem)]
                }
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn apply(&mut self, pick: &Pick) -> Result<(), Rejection> {
        match self {
            Self::Hole => {
                *self = match pick {
                    Pick::Value(value) if value.as_node().is_some_and(|node| node.is_type()) => {
                        Self::Value(value.clone())
                    }
                    Pick::Form(
                        form @ (ValueForm::TypeOptional
                        | ValueForm::TypeList
                        | ValueForm::TypeMap
                        | ValueForm::TypeBind),
                    ) => Self::Wrap(*form, Box::new(Self::Hole)),
                    Pick::Form(ValueForm::TypeRecord) => Self::Record { fields: Vec::new(), closed: false },
                    Pick::Form(ValueForm::TypeSymbols) => {
                        Self::Symbols { names: Vec::new(), naming: true, closed: false }
                    }
                    _ => return Err(refused()),
                }
            }
            Self::Wrap(_, part) => return part.apply(pick),
            Self::Record { fields, closed: false } => {
                if let Some((name, part)) =
                    fields.iter_mut().find(|(name, part)| name.is_none() || !part.complete())
                {
                    if name.is_none() {
                        let Pick::Name(next) = pick else { return Err(refused()) };
                        *name = Some(next.as_str().into());
                    } else {
                        return part.apply(pick);
                    }
                } else {
                    match pick {
                        Pick::AddItem => fields.push((None, Self::Hole)),
                        Pick::Finish => {
                            if let Self::Record { closed, .. } = self {
                                *closed = true;
                            }
                        }
                        _ => return Err(refused()),
                    }
                }
            }
            Self::Symbols { names, naming, closed: false } => match pick {
                Pick::Name(name) if *naming => {
                    names.push(name.as_str().into());
                    *naming = false;
                }
                Pick::AddItem if !*naming => *naming = true,
                Pick::Finish if !*naming && !names.is_empty() => {
                    if let Self::Symbols { closed, .. } = self {
                        *closed = true;
                    }
                }
                _ => return Err(refused()),
            },
            _ => return Err(refused()),
        }
        Ok(())
    }

    pub(super) fn fresh_name(&self) -> String {
        match self {
            Self::Wrap(_, part) => part.fresh_name(),
            Self::Record { fields, .. } => {
                if let Some((Some(_), part)) =
                    fields.iter().find(|(name, part)| name.is_none() || !part.complete())
                {
                    return part.fresh_name();
                }
                fresh("field-", fields.iter().filter_map(|(name, _)| name.as_deref()))
            }
            Self::Symbols { names, .. } => fresh("symbol-", names.iter().map(|name| name.as_ref())),
            _ => String::new(),
        }
    }

    pub(super) fn completions(
        &self,
        draft: &ValueDraft,
        types: &EditorContext<'_>,
        accept: &mut dyn FnMut(Value) -> bool,
    ) -> bool {
        if self.complete() {
            return accept(self.value());
        }
        match self {
            Self::Hole => atoms(draft, types).into_iter().any(|choice| match choice.pick {
                Pick::Value(value) => accept(value),
                _ => false,
            }),
            Self::Wrap(form, part) => part.completions(draft, types, &mut |value| {
                accept(Self::Wrap(*form, Box::new(Self::Value(value))).value())
            }),
            Self::Record { fields, .. } => {
                if let Some(index) = fields.iter().position(|(name, part)| name.is_none() || !part.complete())
                {
                    let mut next = self.clone();
                    let Self::Record { fields, .. } = &mut next else { return false };
                    if fields[index].0.is_none() {
                        fields[index].0 = Some(self.fresh_name().into());
                    }
                    let part = fields[index].1.clone();
                    part.completions(draft, types, &mut |value| {
                        let mut completed = next.clone();
                        let Self::Record { fields, .. } = &mut completed else { return false };
                        fields[index].1 = Self::Value(value);
                        completed.completions(draft, types, accept)
                    })
                } else {
                    accept(self.value())
                }
            }
            Self::Symbols { names, naming, .. } => {
                let mut names = names.clone();
                if *naming {
                    names.push(self.fresh_name().into());
                }
                !names.is_empty() && accept(Self::Symbols { names, naming: false, closed: true }.value())
            }
            Self::Value(_) => false,
        }
    }
}

fn refused() -> Rejection {
    Rejection::new("This choice does not fill the type part.")
}
fn choice(label: &str, pick: Pick) -> Choice {
    Choice { label: label.into(), pick }
}
fn name_choices(name: &str) -> Vec<Choice> {
    vec![
        choice(name, Pick::Name(name.into())),
        choice(
            "<name>",
            Pick::Input(Input { kind: super::super::InputKind::Name, key: String::new(), range: None }),
        ),
    ]
}
fn fresh<'a>(prefix: &str, names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<_> = names.collect();
    let mut n = 1;
    loop {
        let name = format!("{prefix}{n}");
        if !names.contains(&name.as_str()) {
            return name;
        }
        n += 1;
    }
}

pub(super) fn atoms(draft: &ValueDraft, types: &EditorContext<'_>) -> Vec<Choice> {
    let builtin = |name: &str, args| expr(Node::TBuiltin { name: name.into(), args });
    let mut values: Vec<_> = [
        "any", "angle", "boolean", "color", "datapath", "duration", "expr", "file", "font", "image",
        "length", "number", "path", "symbol", "text", "thing", "time", "vector",
    ]
    .into_iter()
    .map(|name| builtin(name, Vec::new()))
    .collect();
    values.extend(types.local_names().map(|name| expr(Node::TNamed { package: None, name: name.into() })));
    values.extend(
        types
            .engine()
            .names()
            .map(|name| expr(Node::TNamed { package: Some("desen".into()), name: name.into() })),
    );
    values.push(builtin("handle", vec![builtin("none", Vec::new())]));
    if let Some(contract) = &draft.state.baseline.contract {
        values.extend(contract.actions.iter().map(|member| builtin("handle", vec![member.result.clone()])));
        values.extend(contract.data.iter().map(|member| builtin("source", vec![member.result.clone()])));
    }
    for result in crate::check::editor_request_results() {
        let source = format!("{{ $t: handle<{result}> }}");
        if let Ok(value) = crate::syntax::parse_value("structure.parameters", &source)
            && let Some(Node::Declarations { entries }) = value.as_node()
            && let Some(ty) = entries.first().and_then(|entry| entry.ty.as_ref())
        {
            values.push(ty.clone());
        }
    }
    let optional: Vec<_> = values.iter().cloned().map(|ty| expr(Node::TOptional { ty })).collect();
    values.extend(optional);
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for value in values {
        let value = crate::syntax::normal::normalize_value(&value);
        if let Ok(ty) = lower(&value, NameContext::Package)
            && !seen.contains(&ty)
        {
            out.push(choice(&ty.to_string(), Pick::Value(value)));
            seen.push(ty);
        }
    }
    out
}
