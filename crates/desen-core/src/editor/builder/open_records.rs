//! Record names are authored choices; map keys remain literal text.

use super::*;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct OpenRecord {
    context: Hole,
    item: Hole,
    entries: Vec<(Option<Rc<str>>, Part)>,
    map: bool,
    closed: bool,
}

impl OpenRecord {
    pub(super) fn new(context: Hole, item: Type, map: bool) -> Self {
        Self {
            item: Hole { ty: item, hints: Vec::new(), ..context.clone() },
            context,
            entries: Vec::new(),
            map,
            closed: false,
        }
    }

    pub(super) fn constant(&self) -> bool {
        self.context.constant
    }

    pub(super) fn complete(&self) -> bool {
        self.closed && self.entries.iter().all(|(name, part)| name.is_some() && part.complete())
    }

    pub(super) fn expression(&self) -> Option<&Part> {
        self.entries
            .iter()
            .find(|(name, part)| name.is_none() || !part.complete())
            .filter(|(name, _)| name.is_some())
            .map(|(_, part)| part)
    }

    pub(super) fn expression_mut(&mut self) -> Option<&mut Part> {
        self.entries
            .iter_mut()
            .find(|(name, part)| name.is_none() || !part.complete())
            .filter(|(name, _)| name.is_some())
            .map(|(_, part)| part)
    }

    pub(super) fn any_part_mut(&mut self, visit: &mut dyn FnMut(&mut Part) -> bool) -> bool {
        self.entries.iter_mut().any(|(_, part)| visit(part))
    }

    fn naming(&self) -> bool {
        self.entries.iter().any(|(name, _)| name.is_none())
    }

    fn fresh_name(&self) -> String {
        for n in 1.. {
            let name = format!("field-{n}");
            if !self.entries.iter().any(|(old, _)| old.as_deref() == Some(name.as_str())) {
                return name;
            }
        }
        unreachable!()
    }

    pub(super) fn name_samples(&self, types: &EditorContext<'_>) -> Vec<Pick> {
        let mut names = Vec::new();
        for ty in self.context.hints.iter().cloned().chain(result_hint_types(&self.context, types)) {
            for ty in structural(&ty, types) {
                if let Type::Record(fields) = ty {
                    for field in fields.iter() {
                        if !names.contains(&field.name)
                            && !self.entries.iter().any(|(name, _)| name.as_ref() == Some(&field.name))
                        {
                            names.push(field.name.clone());
                        }
                    }
                }
            }
        }
        let mut out: Vec<_> = names.into_iter().map(|name| Pick::Name(name.to_string())).collect();
        let generated = self.fresh_name();
        if !out.iter().any(|old| old == &Pick::Name(generated.clone())) {
            out.push(Pick::Name(generated));
        }
        out
    }

    pub(super) fn choices(&self, types: &EditorContext<'_>) -> Vec<Choice> {
        let choice = |label: String, pick| Choice { label, pick };
        if self.naming() {
            let mut visible = self.clone();
            visible.context.result_hints.clear();
            let mut out: Vec<_> = visible
                .name_samples(types)
                .into_iter()
                .map(|pick| {
                    let Pick::Name(name) = &pick else { unreachable!() };
                    choice(name.clone(), pick)
                })
                .collect();
            let kind = if self.map { super::super::InputKind::Text } else { super::super::InputKind::Name };
            out.push(choice(kind.label(), Pick::Input(Input { kind, key: String::new(), range: None })));
            return out;
        }
        if self.closed || self.expression().is_some() {
            return Vec::new();
        }
        vec![choice("add field".into(), Pick::AddItem), choice("finish".into(), Pick::Finish)]
    }

    pub(super) fn apply(&mut self, pick: &Pick) -> Result<(), Rejection> {
        let refused = || Rejection::new("The choice does not fill this record part.");
        if self.naming() {
            let name = match pick {
                Pick::Name(name) if self.map || crate::syntax::lexer::is_name(name) => name.as_str(),
                Pick::Value(Value::Text(name)) if self.map => name.as_ref(),
                _ => return Err(refused()),
            };
            if self.entries.iter().any(|(old, _)| old.as_deref() == Some(name)) {
                return Err(refused());
            }
            let (slot, _) = self.entries.iter_mut().find(|(name, _)| name.is_none()).ok_or_else(refused)?;
            *slot = Some(name.into());
            return Ok(());
        }
        if self.closed || self.expression().is_some() {
            return Err(refused());
        }
        match pick {
            Pick::AddItem => self.entries.push((None, Part::Hole(self.item.clone()))),
            Pick::Finish => self.closed = true,
            _ => return Err(refused()),
        }
        Ok(())
    }

    pub(super) fn prefix_choices(&self, types: &EditorContext<'_>) -> Vec<Part> {
        if !self.closed && self.expression().is_some() {
            self.candidates(types).into_iter().map(|open| Part::OpenRecord(Box::new(open))).collect()
        } else {
            vec![Part::OpenRecord(Box::new(self.clone()))]
        }
    }

    fn candidates(&self, types: &EditorContext<'_>) -> Vec<Self> {
        let named = if self.naming() {
            self.name_samples(types)
                .into_iter()
                .filter_map(|pick| {
                    let mut next = self.clone();
                    next.apply(&pick).is_ok().then_some(next)
                })
                .collect::<Vec<_>>()
        } else {
            vec![self.clone()]
        };
        let mut candidates = Vec::new();
        for open in named {
            if open.closed {
                candidates.push(open);
                continue;
            }
            for hint in result_hint_types(&open.context, types) {
                let Type::Record(fields) = hint else { continue };
                let mut next = open.clone();
                for field in fields.iter() {
                    if let Some((_, part)) =
                        next.entries.iter_mut().find(|(name, _)| name.as_ref() == Some(&field.name))
                    {
                        guide_result(part, &field.ty, types);
                    }
                    if assignable(&Type::None, &field.ty, types)
                        || next.entries.iter().any(|(name, _)| name.as_ref() == Some(&field.name))
                        || !next.map && !crate::syntax::lexer::is_name(&field.name)
                    {
                        continue;
                    }
                    let mut item = next.item.clone();
                    if assignable(&field.ty, &item.ty, types) {
                        item.ty = field.ty.clone();
                    } else if !item.result_hints.contains(&field.ty) {
                        item.result_hints.push(field.ty.clone());
                    }
                    next.entries.push((Some(field.name.clone()), Part::Hole(item)));
                }
                if !candidates.contains(&next) {
                    candidates.push(next);
                }
            }
            if !candidates.contains(&open) {
                candidates.push(open.clone());
            }
            // An open record can still gain an authored field, just as an
            // open list can gain an item. This private name only witnesses
            // that continuation; the public draft still asks for a name.
            let mut next = open.clone();
            next.entries.push((Some(next.fresh_name().into()), Part::Hole(next.item.clone())));
            if !candidates.contains(&next) {
                candidates.push(next);
            }
        }
        candidates
    }

    pub(super) fn value(&self) -> Value {
        record(self.entries.iter().filter_map(|(name, part)| Some((name.clone()?, part.value()))))
    }

    pub(super) fn refresh(&mut self, draft: &ValueDraft, types: &EditorContext<'_>, scope: &EditorScope) {
        for (_, part) in &mut self.entries {
            refresh_operands(part, draft, types, scope);
        }
    }
}

pub(super) fn inherit(
    part: &mut Part,
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    values: &[Value],
) {
    inherit_scoped(
        part,
        draft,
        types,
        &values.iter().cloned().map(|value| (value, scope.clone())).collect::<Vec<_>>(),
    );
}

pub(super) fn inherit_scoped(
    part: &mut Part,
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    values: &[(Value, EditorScope)],
) {
    let context = match part {
        Part::Hole(context) if context.ty == Type::Any => context,
        Part::OpenRecord(record) if !record.map => &mut record.context,
        _ => return,
    };
    let line = &draft.state.line;
    for (value, scope) in values {
        // Field names stay available when a prior arm's values require facts
        // that do not hold in this arm. Only names are inherited here.
        let names = match value {
            Value::Record(fields) => Some(fields.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>()),
            _ => match value.as_node() {
                Some(Node::Record { entries }) => {
                    Some(entries.iter().map(|(name, _)| name.clone()).collect())
                }
                _ => None,
            },
        };
        let hint =
            names.map(|names| Type::record(names.into_iter().map(|name| (name, Type::Any)))).or_else(|| {
                crate::check::editor_infer(types, &line.thing.identity(), &line.key, scope, value)
                    .map(|read| read.ty)
            });
        if let Some(hint) = hint
            && !context.hints.contains(&hint)
        {
            context.hints.push(hint);
        }
    }
}

pub(super) fn complete(
    draft: &ValueDraft,
    open: &OpenRecord,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    let origin = Part::OpenRecord(Box::new(open.clone()));
    open.candidates(types).into_iter().any(|mut open| {
        // This private candidate witnesses exactly its selected fields.
        // Later probes must not repair it with another future field.
        open.closed = true;
        // An authored value in this exact candidate cannot be repaired by
        // searching its later fields. Keep those fields as real holes so
        // the ordinary checker still sees every unresolved result choice.
        let line = &draft.state.line;
        if !open.context.constant
            && !crate::check::editor_result_fits(
                types,
                &line.thing.identity(),
                &line.key,
                scope,
                &Type::Any,
                |_| witness_part(draft, &origin, Part::Value(open.value())).state.root.value(),
            )
        {
            return false;
        }
        let names: Vec<_> = open.entries.iter().filter_map(|(name, _)| name.clone()).collect();
        let values: Vec<_> = open.entries.iter().map(|(_, part)| part.clone()).collect();
        sequence_parts(
            draft,
            &origin,
            &values,
            false,
            &|parts| {
                let mut next = open.clone();
                next.entries = names.iter().cloned().map(Some).zip(parts).collect();
                Part::OpenRecord(Box::new(next))
            },
            types,
            scope,
            &mut seen.clone(),
            &mut Vec::new(),
            &mut |values| {
                values.iter().all(|value| expression_valid(draft, types, value, &open.item, scope))
                    && accept(record(names.iter().cloned().zip(values)))
            },
        )
    })
}

// An authored field type guides only this private candidate's result.
// Operands keep their language-defined domains and existing values stay
// intact. The original, unguided record remains a separate candidate.
fn guide_result(part: &mut Part, ty: &Type, types: &EditorContext<'_>) {
    let context = match part {
        Part::Hole(context)
        | Part::Read { context, .. }
        | Part::CallTarget(context)
        | Part::Call { context, .. }
        | Part::Unary { context, .. }
        | Part::Binary { context, .. }
        | Part::Index { context, .. }
        | Part::Text { context, .. }
        | Part::Record { context, .. } => context,
        Part::OpenRecord(open) => &mut open.context,
        Part::Conditional { then, otherwise, .. } => {
            guide_result(then, ty, types);
            guide_result(otherwise, ty, types);
            return;
        }
        _ => return,
    };
    if assignable(ty, &context.ty, types) {
        context.ty = ty.clone();
    } else if !context.result_hints.contains(ty) {
        context.result_hints.push(ty.clone());
    }
}
