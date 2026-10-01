//! A repeat clause shares the value draft, source model and checker scope.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Alias {
    Item,
    Index,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Repeat {
    started: bool,
    source: Box<Part>,
    item: Option<Rc<str>>,
    index: Option<Rc<str>>,
    naming: Option<Alias>,
    key: Option<Box<Part>>,
    closed: bool,
    context: Hole,
}

impl Repeat {
    pub(super) fn new(document: &Package, line: &LineRef, context: Hole) -> Self {
        let item = needs_alias(document, line).then(|| fresh_name(document, line, "item", &[]).into());
        Self {
            started: false,
            source: Box::new(Part::Hole(Hole {
                ty: Type::Any,
                whole: false,
                hints: vec![Type::list(Type::Any), Type::Map(Box::new(Type::Any))],
                ..context.clone()
            })),
            item,
            index: None,
            naming: None,
            key: None,
            closed: false,
            context,
        }
    }

    pub(super) fn complete(&self) -> bool {
        self.started
            && self.closed
            && self.naming.is_none()
            && self.source.complete()
            && self.key.as_ref().is_none_or(|key| key.complete())
    }

    pub(super) fn expression(&self) -> Option<&Part> {
        if !self.started || self.naming.is_some() {
            None
        } else if !self.source.complete() {
            Some(&self.source)
        } else {
            self.key.as_deref().filter(|key| !key.complete())
        }
    }

    pub(super) fn expression_mut(&mut self) -> Option<&mut Part> {
        if !self.started || self.naming.is_some() {
            None
        } else if !self.source.complete() {
            Some(&mut self.source)
        } else {
            self.key.as_deref_mut().filter(|key| !key.complete())
        }
    }

    pub(super) fn any_part_mut(&mut self, visit: &mut dyn FnMut(&mut Part) -> bool) -> bool {
        visit(&mut self.source) || self.key.as_deref_mut().is_some_and(visit)
    }

    fn source_value(&self, source: Value, key: Option<Value>) -> Value {
        expr(Node::Repeat { source, item: self.item.clone(), index: self.index.clone(), key })
    }

    pub(super) fn value(&self) -> Value {
        if self.started {
            self.source_value(self.source.value(), self.key.as_ref().map(|key| key.value()))
        } else {
            hole()
        }
    }

    /// A call's early result check still has an open key slot. Its hole
    /// exists only in this private probe, never in the authored draft.
    pub(super) fn checking_value(&self) -> Value {
        self.source_value(
            self.source.value(),
            self.key.as_ref().map(|key| key.value()).or_else(|| (!self.closed).then(hole)),
        )
    }

    fn key_scope(&self, draft: &ValueDraft, source: &Value, scope: &EditorScope) -> EditorScope {
        let mut scope = scope.clone();
        let mut edit = crate::editor::tree::Edit::new(&draft.state.baseline);
        if edit.run(&Command::Set(draft.state.line.clone(), self.source_value(source.clone(), None))).is_ok()
        {
            scope.document = Some(Rc::new(edit.document));
            scope.repeat_key = true;
        }
        scope
    }

    pub(super) fn scope(&self, draft: &ValueDraft, scope: &mut EditorScope) {
        if self.source.complete() && self.key.as_ref().is_some_and(|key| !key.complete()) {
            *scope = self.key_scope(draft, &self.source.value(), scope);
        }
    }

    pub(super) fn name_sample(&self, draft: &ValueDraft) -> Pick {
        let prefix = if self.naming == Some(Alias::Index) { "index" } else { "item" };
        let name = if self.item.is_none() && self.index.is_none() {
            prefix.to_string()
        } else {
            let other = if self.naming == Some(Alias::Index) { &self.item } else { &self.index };
            fresh_name(&draft.state.baseline, &draft.state.line, prefix, &[other.as_deref()])
        };
        Pick::Name(name)
    }

    pub(super) fn choices(&self, draft: &ValueDraft) -> Vec<Choice> {
        let choice = |label: &str, pick| Choice { label: label.into(), pick };
        if !self.started {
            return vec![choice("<repeat>", Pick::Form(ValueForm::Repeat))];
        }
        if self.naming.is_some() {
            let pick = self.name_sample(draft);
            let Pick::Name(name) = &pick else { return Vec::new() };
            return vec![
                choice(name, pick.clone()),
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
        if self.closed || self.expression().is_some() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.key.is_none() {
            for name in ["item", "index", "key"] {
                out.push(choice(name, Pick::Field(name.into())));
            }
        }
        out.push(choice("finish", Pick::Finish));
        out
    }

    pub(super) fn apply(&mut self, draft: &ValueDraft, pick: &Pick) -> Result<(), Rejection> {
        let refused = || Rejection::new("The choice does not fill this part of the repeat.");
        if !self.started && matches!(pick, Pick::Form(ValueForm::Repeat)) {
            self.started = true;
            return Ok(());
        }
        if let Some(alias) = self.naming {
            let Pick::Name(name) = pick else { return Err(refused()) };
            if !crate::syntax::lexer::is_var_name(name) || name_taken(draft, name) {
                return Err(refused());
            }
            match alias {
                Alias::Item => self.item = Some(name.as_str().into()),
                Alias::Index => {
                    self.item.get_or_insert_with(|| "item".into());
                    self.index = Some(name.as_str().into());
                }
            }
            self.naming = None;
            return Ok(());
        }
        if !self.started || !self.source.complete() || self.closed {
            return Err(refused());
        }
        match pick {
            Pick::Field(field) if field == "item" && self.key.is_none() => self.naming = Some(Alias::Item),
            Pick::Field(field) if field == "index" && self.key.is_none() => self.naming = Some(Alias::Index),
            Pick::Field(field) if field == "key" && self.key.is_none() => {
                self.key = Some(Box::new(self.key_hole()));
            }
            Pick::Finish => self.closed = true,
            _ => return Err(refused()),
        }
        Ok(())
    }

    fn key_hole(&self) -> Part {
        Part::Hole(Hole { ty: crate::check::editor_repeat_key_type(), whole: false, ..self.context.clone() })
    }

    pub(super) fn refresh(&mut self, draft: &ValueDraft, types: &EditorContext<'_>, scope: &EditorScope) {
        refresh_operands(&mut self.source, draft, types, scope);
        if self.source.complete() {
            let inner = self.key_scope(draft, &self.source.value(), scope);
            if let Some(key) = &mut self.key {
                refresh_operands(key, draft, types, &inner);
            }
        }
    }
}

pub(super) fn complete_repeat(
    draft: &ValueDraft,
    repeat: &Repeat,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    if repeat.naming.is_some() {
        let mut next = repeat.clone();
        if next.apply(draft, &repeat.name_sample(draft)).is_err() {
            return false;
        }
        let witness = witness_part(
            draft,
            &Part::Repeat(Box::new(repeat.clone())),
            Part::Repeat(Box::new(next.clone())),
        );
        return complete_repeat(&witness, &next, types, scope, seen, accept);
    }
    let line = &draft.state.line;
    let inherited = seen.fresh();
    completions(draft, &repeat.source, types, scope, seen, &mut |source| {
        let Some(info) =
            crate::check::editor_repeat_source(types, &line.thing.identity(), &line.key, scope, &source)
        else {
            return false;
        };
        if repeat.key.is_none() && info.default_key && accept(repeat.source_value(source.clone(), None)) {
            return true;
        }
        if repeat.closed && repeat.key.is_none() {
            return false;
        }
        let scope = repeat.key_scope(draft, &source, scope);
        let key = repeat.key.as_deref().cloned().unwrap_or_else(|| repeat.key_hole());
        let mut next = repeat.clone();
        next.source = Box::new(Part::Value(source.clone()));
        next.key = Some(Box::new(key.clone()));
        let witness =
            witness_part(draft, &Part::Repeat(Box::new(repeat.clone())), Part::Repeat(Box::new(next)));
        completions(&witness, &key, types, &scope, &mut inherited.clone(), &mut |key| {
            accept(repeat.source_value(source.clone(), Some(key)))
        })
    })
}

fn needs_alias(document: &Package, line: &LineRef) -> bool {
    let Some(tree) = crate::editor::tree::tree(document, &line.thing) else { return false };
    crate::editor::tree::preorder(tree).iter().any(|(id, path)| {
        if *path == line.thing.path
            || !(path.starts_with(&line.thing.path) || line.thing.path.starts_with(path))
        {
            return false;
        }
        tree.get(*id).and_then(|thing| thing.property("structure.each")).is_some_and(|member| {
            matches!(member.value.as_node(), Some(Node::Repeat { item, index, .. })
                if item.is_none() && index.is_none()
                    || item.as_deref() == Some("item")
                    || index.as_deref() == Some("index"))
        })
    })
}

fn fresh_name(document: &Package, line: &LineRef, prefix: &str, other: &[Option<&str>]) -> String {
    let taken = crate::editor::tree::tree(document, &line.thing)
        .map(crate::editor::names::var_names)
        .unwrap_or_default();
    let mut n = 1;
    loop {
        let name = format!("{prefix}{n}");
        if !taken.contains(&name) && !other.contains(&Some(name.as_str())) {
            return name;
        }
        n += 1;
    }
}
