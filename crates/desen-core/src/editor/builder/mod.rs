//! Typed value drafts (08 §8.6). A draft owns no accepted document edits.
//! Each line answer has a concrete completion checked by `Editor::judge`;
//! the builder uses one completion per open part, not a search over trees.
//! This first slice covers scalar values, scope references, conditionals,
//! basic operators, records, maps, local states, state writes and unary contract actions.
//! Bind arguments select writable cells through the same checker.
//! Reference operands prove a checker-valid navigation step; only Use
//! installs the prefix through the outer line's global judge.
//! Call argument packs and callback bodies share these questions and the
//! native checker. Other expression forms and the full language adapter
//! remain incomplete.

mod adapter;
mod language;
pub(in crate::editor) use language::LanguageCache;
pub use language::{value_builder, value_builder_operations};
mod context;
mod declaration;
mod target;
mod types;
pub use target::BuilderTarget;
use types::TypeDraft;
pub use types::TypeForm;
mod draft;
mod matching;
mod object;
pub use matching::MatchForm;
mod reference;
mod text;
pub use reference::{ReferenceBrowser, ReferenceEntry, ReferenceOperand, ReferenceOperation};
#[cfg(test)]
mod tests;

use std::rc::Rc;

use crate::editor::{Command, Editor, Input, InputKind, LineRef, Pick, Rejection, facet, tree};
use crate::syntax::node::{BinaryOp, Node, UnaryOp, expr};
use crate::types::{Type, assignable};
use crate::value::Value;
use context::Context;
use draft::{Cursor, Draft};
use matching::{MatchDraft, Shape};
use object::{Object, ObjectKind};
use text::TextTemplate;

/// A reference resolved and typed by the package checker at the draft site.
#[derive(Debug, Clone, PartialEq)]
pub struct BuilderBinding {
    pub label: String,
    pub value: Value,
    pub ty: Type,
}

/// A typed answer to one builder question. Callers choose an offered
/// answer; constructing a different answer does not bypass validation.
#[derive(Debug, Clone, PartialEq)]
pub enum BuilderPick {
    Type(Value),
    TypeConstructor(TypeForm),
    AddType,
    AddTypeField,
    TypeName(String),
    Value(Value),
    Input(InputKind),
    Unary(UnaryOp, Type),
    Binary(BinaryOp, Type, Type),
    Conditional,
    Lambda(usize),
    Match(MatchForm),
    AddMatchSubject,
    MatchArms,
    AddMatchArm,
    DefaultMatchArm,
    Pattern(Value),
    PatternTuple,
    PatternAlternatives,
    AddPattern,
    UsePattern,
    TextTemplate,
    AddText,
    AddTextExpression,
    SetState(String),
    ToggleState(String),
    IncrementState(String),
    SetTarget(Value),
    ToggleTarget(Value),
    IncrementTarget(Value),
    Invoke(String),
    List,
    AddItem,
    Record(Type),
    AddField(String),
    Object(Type),
    ObjectKey(String),
    AddEntry,
    AddState(Type),
    AddDeclaration,
    EntryName(String),
    EntryDefault,
    InferType,
    EntryRange,
    EntryKey,
    EntryPayload,
    DataMember(String),
    AddMemberArgument(String),
    Done,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuilderChoice {
    pub label: String,
    pub pick: BuilderPick,
}

/// The next unfinished part. `expected` is absent only at a collection's
/// add-or-finish question or an inferred record's field-name question.
/// A line choice has a globally valid completion. A reference operand
/// choice proves a valid navigation step; Use still judges the outer line.
#[derive(Debug, Clone, PartialEq)]
pub struct BuilderQuestion {
    pub expected: Option<Type>,
    pub choices: Vec<BuilderChoice>,
}

/// An immutable value draft bound to the editor document it read. Human
/// and agent clients use the same questions and answers. Holes stay here;
/// `finish` produces a normal command only after every part is complete.
#[derive(Debug, Clone)]
pub struct ValueBuilder {
    editor: Editor,
    target: BuilderTarget,
    context: Context,
    draft: Draft,
    frame: Option<Rc<reference::Frame>>,
    scope_expected: bool,
}

impl Editor {
    /// Starts the shared builder at a real line or type site. Entry types use
    /// their existing entry identity and the explicit `type` part selector.
    pub fn builder_at(&self, identity: &str, part: Option<&str>) -> Result<ValueBuilder, Rejection> {
        if part.is_none()
            && let Some(target) = BuilderTarget::entry_at(self, identity)
        {
            return self.declaration_builder(target);
        }
        if part.is_none()
            && let Some(line) = LineRef::from_identity(identity)
        {
            return self.value_builder(&line);
        }
        if part.is_some_and(|part| part != "type") {
            return Err(Rejection::new("The builder part must be type when present."));
        }
        let target = BuilderTarget::type_at(self, identity, part.is_some())?;
        let seed = target
            .current_type(self)
            .filter(|value| !crate::syntax::normal::has_hole(value))
            .unwrap_or_else(|| types::builtin("number"));
        let builder = ValueBuilder {
            editor: self.clone(),
            target,
            context: Context::for_types(self),
            draft: Draft::TypeHole(seed),
            frame: None,
            scope_expected: false,
        };
        if builder.question().is_none_or(|question| question.choices.is_empty()) {
            return Err(Rejection::new("This type site has no proven completion."));
        }
        Ok(builder)
    }

    fn declaration_builder(&self, target: BuilderTarget) -> Result<ValueBuilder, Rejection> {
        let BuilderTarget::Entry { line, name, event } = &target else {
            return Err(Rejection::new("Choose an existing declaration entry."));
        };
        let context = Context::of(self, line)?;
        let node = tree::thing(self.document(), &line.thing)
            .and_then(|thing| thing.property(&line.key))
            .and_then(|member| member.value.as_node())
            .ok_or_else(|| Rejection::new("The declaration no longer exists."))?;
        let (entries, events) = match node {
            Node::Declarations { entries } => (entries.clone(), None),
            Node::EventDeclarations { entries } => (Vec::new(), Some(entries.clone())),
            _ => return Err(Rejection::new("Choose a native declaration entry.")),
        };
        let mut builder = ValueBuilder {
            editor: self.clone(),
            target: target.clone(),
            context,
            draft: Draft::Declarations { entries, events, additions: Vec::new(), open: false },
            frame: None,
            scope_expected: true,
        };
        let kind =
            declaration::Kind::of(&line.key).ok_or_else(|| Rejection::new("Unsupported declaration key."))?;
        let mut entry = declaration::Entry::new(kind, name.clone());
        entry.pending_name = false;
        let Draft::Declarations { entries, events, additions, open } = &mut builder.draft else {
            return Err(Rejection::new("Choose a native declaration entry."));
        };
        if *event {
            let (index, original) = events
                .as_ref()
                .and_then(|events| events.iter().enumerate().find(|(_, entry)| &*entry.name == name))
                .ok_or_else(|| Rejection::new("The event no longer exists."))?;
            entry.position = Some(index);
            entry.typed = original.payload.is_some();
            if let Some(payload) = &original.payload {
                entry.ty = Box::new(Draft::TypeHole(payload.clone()));
            }
        } else {
            let (index, original) = entries
                .iter()
                .enumerate()
                .find(|(_, entry)| &*entry.name == name)
                .ok_or_else(|| Rejection::new("The declaration no longer exists."))?;
            entry.position = Some(index);
            entry.range = original.range.clone();
            entry.key = original.key.clone();
            entry.key_generated = false;
            let seed = original
                .ty
                .clone()
                .or_else(|| {
                    builder.context.bindings.iter().find_map(|binding| {
                        matches!(binding.value.as_node(), Some(Node::Var { name: found }) if &**found == name)
                            .then(|| crate::syntax::parse_type(&binding.ty.to_string()).ok())
                            .flatten()
                    })
                })
                .unwrap_or_else(|| types::builtin("number"));
            entry.ty = Box::new(Draft::TypeHole(seed));
            if kind == declaration::Kind::Persistence {
                entry.pending_text = Some(declaration::TextPart::Key);
            }
            if kind == declaration::Kind::History {
                entry.pending_name = true;
            }
        }
        *open = false;
        additions.push(Draft::Entry(entry));
        builder.target = target;
        builder.prepare_declarations();
        if builder.question().is_none_or(|question| question.choices.is_empty()) {
            return Err(Rejection::new("This declaration entry has no proven replacement."));
        }
        Ok(builder)
    }

    /// Starts a supported value draft without changing this editor. An
    /// unsupported site or a site with no proven completion is refused.
    pub fn value_builder(&self, line: &LineRef) -> Result<ValueBuilder, Rejection> {
        let context = Context::of(self, line)?;
        let mut builder = ValueBuilder {
            editor: self.clone(),
            target: BuilderTarget::Line(line.clone()),
            context,
            draft: Draft::Value(Value::None),
            frame: None,
            scope_expected: true,
        };
        if builder.context.declarations {
            let entries = tree::thing(self.document(), &line.thing)
                .and_then(|thing| thing.property(&line.key))
                .and_then(|m| m.value.as_node())
                .and_then(|node| match node {
                    Node::Declarations { entries } => Some(entries.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            let events = (line.key == "events.custom").then(|| {
                tree::thing(self.document(), &line.thing)
                    .and_then(|thing| thing.property(&line.key))
                    .and_then(|m| m.value.as_node())
                    .and_then(|node| match node {
                        Node::EventDeclarations { entries } => Some(entries.clone()),
                        _ => None,
                    })
                    .unwrap_or_default()
            });
            builder.draft = Draft::Declarations { entries, events, additions: Vec::new(), open: true };
            if crate::syntax::normal::has_hole(&builder.draft.value(false)) {
                return Err(Rejection::new(
                    "Complete the existing state holes before adding states with this builder.",
                ));
            }
        } else {
            let mut seeds = builder.seeds(&builder.context.expected, builder.context.constant, true);
            if builder.context.expected == Type::Action {
                seeds.push(expr(Node::Focus { thing: Value::None }));
            }
            let seed = seeds
                .into_iter()
                .find(|value| self.offered(&Command::Set(line.clone(), value.clone())))
                .or_else(|| {
                    tree::thing(self.document(), &line.thing)
                        .and_then(|thing| {
                            if line.is_argument() {
                                thing.arguments.get(&line.key)
                            } else {
                                thing.property(&line.key)
                            }
                        })
                        .map(|member| member.value.clone())
                        .filter(|value| !crate::syntax::normal::has_hole(value))
                })
                .ok_or_else(|| Rejection::new("This value builder has no proven completion for the line."))?;
            builder.draft =
                Draft::hole(builder.context.expected.clone(), seed, builder.context.constant, true);
        }
        builder.refresh_scope()?;
        if builder.question().is_some_and(|q| q.choices.is_empty()) {
            return Err(Rejection::new("This value builder has no proven completion for the line."));
        }
        Ok(builder)
    }
}

impl ValueBuilder {
    pub fn target(&self) -> &BuilderTarget {
        &self.target
    }

    pub fn formatted_draft(&self) -> Option<String> {
        self.target.format(&self.draft())
    }

    pub(super) fn formatted_draft_with(&self, observe: &mut dyn FnMut(&str) -> bool) -> Option<String> {
        self.target.format_with(&self.draft(), observe)
    }

    pub(super) fn candidate_source_with(
        &self,
        observe: &mut dyn FnMut(&str) -> bool,
    ) -> Result<Option<String>, Rejection> {
        let value = self.draft();
        if let Some(frame) = &self.frame {
            let value = frame.expression(value)?;
            Ok(crate::syntax::printer::format_value_with("value", &value, true, observe))
        } else {
            Ok(self.target.format_with(&value, observe))
        }
    }

    fn line(&self) -> Result<&LineRef, Rejection> {
        self.target.line()
    }

    fn command(&self, value: Value) -> Result<Command, Rejection> {
        self.target.command(&self.editor, value)
    }

    /// Names and types at the authored site. A reference is still offered
    /// only when it also fits the current hole and its whole completion.
    pub fn scope(&self) -> &[BuilderBinding] {
        &self.context.bindings
    }

    /// A document value with visible holes, for presenting the draft.
    pub fn draft(&self) -> Value {
        self.draft.value(false)
    }

    pub fn question(&self) -> Option<BuilderQuestion> {
        let cursor = self.draft.cursor()?;
        let node = self.draft.at(&cursor.path)?;
        let expected = match node {
            Draft::Hole { expected, .. } => Some(expected.clone()),
            Draft::Object(object) if object.pending_key && object.kind == ObjectKind::Map => Some(Type::Text),
            Draft::Text(template) if template.pending_literal => Some(Type::Text),
            Draft::Entry(entry) if entry.pending_text.is_some() => Some(Type::Text),
            _ => None,
        };
        let choices = self
            .candidates(node)
            .into_iter()
            .filter(|choice| {
                if let BuilderPick::Input(kind) = choice.pick {
                    if let Draft::Entry(entry) = node {
                        let pick = match entry.pending_text {
                            Some(declaration::TextPart::Range) => Pick::Value(Value::text("0..100")),
                            Some(declaration::TextPart::Key) => {
                                let current = cursor.path.first().copied().unwrap_or(usize::MAX);
                                let mut occupied = self.persistence_keys(current);
                                occupied.extend(entry.key.iter().cloned());
                                let Some(key) = Self::persistence_key(&entry.name, &occupied) else {
                                    return false;
                                };
                                Pick::Value(Value::text(&key))
                            }
                            None => Pick::Name(entry.name.clone()),
                        };
                        return self.enter_pick(&cursor, pick).is_ok();
                    }
                    if let Draft::Type(ty) = node {
                        return self.enter_pick(&cursor, Pick::Name(ty.input_name())).is_ok();
                    }
                    if matches!(node, Draft::Text(template) if template.pending_literal) {
                        return self.enter_pick(&cursor, Pick::Value(Value::text(""))).is_ok();
                    }
                    if let Draft::Match(_) = node {
                        let input = self.input(kind);
                        if kind == InputKind::Name {
                            return self.enter_pick(&cursor, Pick::Name("member".to_string())).is_ok()
                                || self
                                    .enter_pick(&cursor, Pick::Name("geometry.size.width".to_string()))
                                    .is_ok();
                        }
                        return facet::samples(&input)
                            .into_iter()
                            .any(|value| self.enter_pick(&cursor, Pick::Value(value)).is_ok());
                    }
                    if let Draft::Object(object) = node {
                        let key = object.fresh_name();
                        let pick = if kind == InputKind::Name {
                            Pick::Name(key)
                        } else {
                            Pick::Value(Value::text(&key))
                        };
                        return self.enter_pick(&cursor, pick).is_ok();
                    }
                    let input = self.input(kind);
                    if facet::samples(&input)
                        .into_iter()
                        .any(|value| self.replaced(&cursor, Draft::Value(value)).is_ok())
                    {
                        return true;
                    }
                    if let Draft::Hole { seed, .. } = node {
                        let source = match seed {
                            Value::Text(text) if kind == InputKind::Text => Some(text.to_string()),
                            _ => crate::syntax::format_value("value", seed, true),
                        };
                        if let Some(source) = source
                            && let Ok(Pick::Value(value)) = input.read(&source)
                            && value == *seed
                            && self.replaced(&cursor, Draft::Value(value)).is_ok()
                        {
                            return true;
                        }
                    }
                    // An authored literal can witness a format the generic
                    // samples miss. This value never becomes an answer.
                    if kind == InputKind::Text
                        && let Draft::Hole { seed: Value::Text(text), .. } = node
                    {
                        return self
                            .replaced(&cursor, Draft::Value(Value::text(&format!("{text}-1"))))
                            .is_ok();
                    }
                    return false;
                }
                self.replacement(node, &choice.pick)
                    .and_then(|replacement| self.replaced(&cursor, replacement))
                    .is_ok()
            })
            .collect();
        Some(BuilderQuestion { expected, choices })
    }

    /// Chooses one of the current answers. Literal input answers are
    /// completed with `enter` so their text is read by the existing input
    /// parser rather than accepted as Desen source.
    pub fn choose(&self, choice: &BuilderChoice) -> Result<Self, Rejection> {
        self.choose_with(choice, &mut |_| Ok(()))
    }

    fn choose_with(
        &self,
        choice: &BuilderChoice,
        guard: &mut dyn FnMut(&Self) -> Result<(), Rejection>,
    ) -> Result<Self, Rejection> {
        self.require_choice(choice)?;
        if matches!(choice.pick, BuilderPick::Input(_)) {
            return Err(Rejection::new("Complete a literal input with enter."));
        }
        let cursor = self.draft.cursor().ok_or_else(|| Rejection::new("The draft is already complete."))?;
        let node =
            self.draft.at(&cursor.path).ok_or_else(|| Rejection::new("The draft has no current part."))?;
        self.replaced_with(&cursor, self.replacement(node, &choice.pick)?, guard)
    }

    pub fn enter(&self, choice: &BuilderChoice, text: &str) -> Result<Self, Rejection> {
        self.enter_with(choice, text, &mut |_| Ok(()))
    }

    fn enter_with(
        &self,
        choice: &BuilderChoice,
        text: &str,
        guard: &mut dyn FnMut(&Self) -> Result<(), Rejection>,
    ) -> Result<Self, Rejection> {
        self.require_choice(choice)?;
        let BuilderPick::Input(kind) = choice.pick else {
            return Err(Rejection::new("This answer is not a literal input."));
        };
        let pick = self.input(kind).read(text)?;
        let cursor = self.draft.cursor().ok_or_else(|| Rejection::new("The draft is already complete."))?;
        self.enter_pick_with(&cursor, pick, guard)
    }

    /// Returns the globally valid command. A draft read from an older
    /// document must be rebuilt; it cannot overwrite intervening edits.
    pub fn finish(&self, editor: &Editor) -> Result<Command, Rejection> {
        if self.frame.is_some() {
            return Err(Rejection::new("Complete this reference operand through its browser."));
        }
        if !Rc::ptr_eq(&editor.document, &self.editor.document) {
            return Err(Rejection::new("The document changed while the value was being built."));
        }
        if self.draft.cursor().is_some() {
            return Err(Rejection::new("Complete every part of the value before applying it."));
        }
        let value = self.draft.value(false);
        if crate::syntax::normal::has_hole(&value) {
            return Err(Rejection::new("Complete every hole before applying the value."));
        }
        let command = self.command(value)?;
        editor.judge(&command)?;
        Ok(command)
    }

    fn require_choice(&self, choice: &BuilderChoice) -> Result<(), Rejection> {
        if self.question().is_some_and(|q| q.choices.contains(choice)) {
            Ok(())
        } else {
            Err(Rejection::new("This answer is not one of the current builder choices."))
        }
    }

    fn input(&self, kind: InputKind) -> Input {
        // A nested literal is an expression, even inside an action or a
        // declaration line. The destination line's grammar and ranges
        // apply to the completed value through the package checker.
        Input { kind, key: "value".to_string(), range: None }
    }

    /// Ordinary question/proof construction has no language-host resource guard.
    fn enter_pick(&self, cursor: &Cursor, pick: Pick) -> Result<Self, Rejection> {
        self.enter_pick_with(cursor, pick, &mut |_| Ok(()))
    }

    fn enter_pick_with(
        &self,
        cursor: &Cursor,
        pick: Pick,
        guard: &mut dyn FnMut(&Self) -> Result<(), Rejection>,
    ) -> Result<Self, Rejection> {
        match (self.draft.at(&cursor.path), pick) {
            (Some(Draft::Entry(entry)), Pick::Value(Value::Text(text))) => {
                self.replaced_with(cursor, Draft::Entry(entry.enter_text(&text)?), guard)
            }
            (Some(Draft::Entry(entry)), Pick::Name(name)) => {
                self.replaced_with(cursor, Draft::Entry(entry.enter(&name)?), guard)
            }
            (Some(Draft::Type(ty)), Pick::Name(name)) => self.replaced_with(cursor, ty.enter(&name)?, guard),
            (Some(Draft::Match(matched)), pick) => {
                let next = self.checked_match(matched.enter(pick)?, &cursor.path)?;
                self.replaced_with(cursor, Draft::Match(next), guard)
            }
            (Some(Draft::Text(template)), Pick::Value(Value::Text(text))) if template.pending_literal => {
                self.replaced_with(cursor, Draft::Text(template.with_literal(&text)?), guard)
            }
            (Some(Draft::Object(object)), Pick::Name(name)) if object.kind == ObjectKind::Record => {
                self.replaced_with(cursor, Draft::Object(object.with_key(&name)?), guard)
            }
            (Some(Draft::Object(object)), Pick::Value(Value::Text(key)))
                if object.kind == ObjectKind::Map =>
            {
                self.replaced_with(cursor, Draft::Object(object.with_key(&key)?), guard)
            }
            (Some(Draft::Hole { .. }), Pick::Value(value)) => {
                self.replaced_with(cursor, Draft::Value(value), guard)
            }
            _ => Err(Rejection::new("The input cannot answer the current part.")),
        }
    }

    fn replaced(&self, cursor: &Cursor, replacement: Draft) -> Result<Self, Rejection> {
        self.replaced_with(cursor, replacement, &mut |_| Ok(()))
    }

    fn replaced_with(
        &self,
        cursor: &Cursor,
        replacement: Draft,
        guard: &mut dyn FnMut(&Self) -> Result<(), Rejection>,
    ) -> Result<Self, Rejection> {
        let mut next = self.clone();
        let target = next
            .draft
            .at_mut(&cursor.path)
            .ok_or_else(|| Rejection::new("The draft has no current part."))?;
        *target = replacement;
        if next.draft.nesting() > crate::syntax::lexer::MAX_NESTING {
            return Err(Rejection::new("The value exceeds the language's source nesting limit."));
        }
        guard(&next)?;
        let frame = next.frame.clone();
        if let Some(frame) = &frame {
            let (draft, scope_expected) = frame.prepare(&next)?;
            next.draft = draft;
            next.scope_expected = scope_expected;
        }
        if !next.draft.text_templates_printable() {
            return Err(Rejection::new("This expression cannot be written inside a text template."));
        }
        next.prepare_declarations();
        if next.draft.value(true).nesting() > crate::syntax::lexer::MAX_NESTING {
            return Err(Rejection::new("The value exceeds the language's source nesting limit."));
        }
        guard(&next)?;
        if next.target.is_type()
            || matches!(self.draft.at(&cursor.path), Some(Draft::TypeHole(_) | Draft::Type(_)))
        {
            next.prepare_type(&cursor.path)?;
            next.prepare_declarations();
        } else if let Some(frame) = frame {
            frame.validate(next.draft.value(true))?;
        } else {
            next.editor.judge(&next.command(next.draft.value(true))?)?;
        }
        next.refresh_scope()?;
        Ok(next)
    }

    fn refresh_scope(&mut self) -> Result<(), Rejection> {
        let Some(cursor) = self.draft.cursor() else { return Ok(()) };
        let Some(Draft::Hole { root, .. }) = self.draft.at(&cursor.path) else { return Ok(()) };
        if self.context.lvalue {
            return Ok(());
        }
        let root = *root;
        let scope = self.query_scope(None)?;
        let tokens = self
            .context
            .bindings
            .iter()
            .filter(|b| matches!(b.value.as_node(), Some(Node::Variable { .. })))
            .cloned()
            .collect::<Vec<_>>();
        self.context.bindings.clear();
        self.context.writable.clear();
        for binding in scope.bindings {
            if let Some(label) = crate::syntax::format_value("value", &binding.value, true) {
                if let Some(ty) = binding.writable {
                    self.context.writable.insert(label.clone(), ty);
                }
                self.context.bindings.push(BuilderBinding { label, value: binding.value, ty: binding.ty });
            }
        }
        self.context.bindings.extend(tokens);
        if self.scope_expected
            && !root
            && let Some(expected) = scope.expected
            && let Some(Draft::Hole { expected: current, fixed, .. }) = self.draft.at_mut(&cursor.path)
            && (!*fixed || expected != Type::Any)
        {
            *current = expected;
        }
        Ok(())
    }

    fn candidates(&self, node: &Draft) -> Vec<BuilderChoice> {
        let mut out = Vec::new();
        let mut add = |label: String, pick| {
            if out.iter().any(|choice: &BuilderChoice| choice.pick == pick) {
                return;
            }
            let mut label = label;
            while out.iter().any(|choice| choice.label == label) {
                label = format!("<{label}>");
            }
            let choice = BuilderChoice { label, pick };
            out.push(choice);
        };
        match node {
            Draft::TypeHole(_) => {
                if let Some(cursor) = self.draft.cursor()
                    && let Some((_, parent)) = cursor.path.split_last()
                    && matches!(self.draft.at(parent), Some(Draft::Entry(entry)) if matches!(entry.kind, declaration::Kind::Local | declaration::Kind::Derived))
                {
                    add("infer type".to_string(), BuilderPick::InferType);
                }
                for value in
                    crate::check::query::written_type_atoms(self.editor.document(), &self.context.types)
                {
                    if let Some(label) = crate::syntax::format_value("value", &value, true) {
                        add(label, BuilderPick::Type(value));
                    }
                }
                for form in [
                    TypeForm::Optional,
                    TypeForm::Bind,
                    TypeForm::List,
                    TypeForm::Map,
                    TypeForm::Source,
                    TypeForm::Handle,
                    TypeForm::Stream,
                    TypeForm::Union,
                    TypeForm::Record,
                    TypeForm::Symbol,
                ] {
                    add(form.label().to_string(), BuilderPick::TypeConstructor(form));
                }
            }
            Draft::Type(ty) if ty.open => {
                for choice in ty.choices() {
                    add(choice.label, choice.pick);
                }
            }
            Draft::Hole { expected, constant, root, test, callbacks, .. } => {
                for (index, callback) in callbacks.iter().enumerate() {
                    let names = callback.params.iter().map(|name| format!("${name}")).collect::<Vec<_>>();
                    let names =
                        if names.len() == 1 { names[0].clone() } else { format!("({})", names.join(", ")) };
                    add(format!("lambda {names}"), BuilderPick::Lambda(index));
                }
                if self.context.lvalue {
                    for binding in &self.context.bindings {
                        add(binding.label.clone(), BuilderPick::Value(binding.value.clone()));
                    }
                    return out;
                }
                for value in self.atoms(expected, *constant, *root) {
                    if *test && matches!(value, Value::Boolean(_)) {
                        continue;
                    }
                    // A hole contains an expression fragment, even when its
                    // owner is a declaration with a different whole-row grammar.
                    if let Some(label) = crate::syntax::format_value("value", &value, true) {
                        add(label, BuilderPick::Value(value));
                    }
                }
                if *test {
                    // A complete test may accept a presence value as well
                    // as a boolean. The checker rejects invalid test types
                    // and presence values nested under not/and/or.
                    for binding in &self.context.bindings {
                        add(binding.label.clone(), BuilderPick::Value(binding.value.clone()));
                    }
                }
                for kind in self.kinds(expected, 0) {
                    add(kind.label(), BuilderPick::Input(kind));
                }
                if !constant {
                    add("text template".to_string(), BuilderPick::TextTemplate);
                    for (form, label) in [
                        (MatchForm::Subject, "match subject"),
                        (MatchForm::Tuple, "match tuple"),
                        (MatchForm::Guard, "match guards"),
                    ] {
                        add(label.to_string(), BuilderPick::Match(form));
                    }
                    let operand = self.context.expand(&expected.non_optional(), 0);
                    for (op, ty) in crate::check::operators::unary_prototypes() {
                        if ty == operand || operand == Type::Any {
                            let label = if op == UnaryOp::Not {
                                "not".to_string()
                            } else if operand == Type::Any {
                                format!("negate ({ty})")
                            } else {
                                "negate".to_string()
                            };
                            add(label, BuilderPick::Unary(op, ty));
                        }
                    }
                    let prototypes = crate::check::operators::binary_prototypes(
                        &self.context.types,
                        expected,
                        self.context.bindings.iter().map(|binding| binding.ty.clone()),
                    );
                    for prototype in prototypes {
                        let op = prototype.op;
                        let (left, right) = (prototype.left, prototype.right);
                        let label = if matches!(op, BinaryOp::And | BinaryOp::Or)
                            || (left == operand
                                && right == operand
                                && matches!(op, BinaryOp::Add | BinaryOp::Sub)
                                && matches!(
                                    operand,
                                    Type::Number | Type::Length | Type::Duration | Type::Angle
                                )) {
                            op.text().to_string()
                        } else if left == right {
                            format!("{} ({left})", op.text())
                        } else {
                            format!("{} ({left}, {right})", op.text())
                        };
                        add(label, BuilderPick::Binary(op, left, right));
                    }
                    if *expected != Type::Action {
                        add("conditional".to_string(), BuilderPick::Conditional);
                    }
                    if *expected == Type::Action {
                        add("if".to_string(), BuilderPick::Conditional);
                        for binding in &self.context.bindings {
                            let Some(ty) = self.context.writable.get(&binding.label) else { continue };
                            let root = match binding.value.as_node() {
                                Some(Node::Var { name }) => Some(name.to_string()),
                                _ => None,
                            };
                            let set = root.as_ref().map_or_else(
                                || BuilderPick::SetTarget(binding.value.clone()),
                                |name| BuilderPick::SetState(name.clone()),
                            );
                            add(format!("set {}", binding.label), set);
                            match self.context.expand(ty, 0) {
                                Type::Boolean => {
                                    let pick = root.as_ref().map_or_else(
                                        || BuilderPick::ToggleTarget(binding.value.clone()),
                                        |name| BuilderPick::ToggleState(name.clone()),
                                    );
                                    add(format!("toggle {}", binding.label), pick);
                                }
                                Type::Number => {
                                    let pick = root.as_ref().map_or_else(
                                        || BuilderPick::IncrementTarget(binding.value.clone()),
                                        |name| BuilderPick::IncrementState(name.clone()),
                                    );
                                    add(format!("increment {}", binding.label), pick);
                                }
                                _ => {}
                            }
                        }
                        for action in
                            self.editor.document().contract.iter().flat_map(|contract| &contract.actions)
                        {
                            add(format!("invoke {}", action.name), BuilderPick::Invoke(action.name.clone()));
                        }
                    }
                }
                if self.list_element(expected, 0).is_some() {
                    add("list".to_string(), BuilderPick::List);
                }
                for record in self.record_types(expected, 0) {
                    add("record".to_string(), BuilderPick::Record(record));
                }
                for object in self.object_types(expected, 0) {
                    let label = if object == Type::Any { "record" } else { "map" };
                    add(label.to_string(), BuilderPick::Object(object));
                }
            }
            Draft::Match(matched) if matched.open => {
                for choice in matched.choices(self) {
                    add(choice.label, choice.pick);
                }
            }
            Draft::Text(template) if template.open => {
                if template.pending_literal {
                    add(InputKind::Text.label(), BuilderPick::Input(InputKind::Text));
                } else {
                    add("add text".to_string(), BuilderPick::AddText);
                    add("add expression".to_string(), BuilderPick::AddTextExpression);
                    add("finish".to_string(), BuilderPick::Done);
                }
            }
            Draft::List { open: true, .. } => {
                add("add item".to_string(), BuilderPick::AddItem);
                add("finish".to_string(), BuilderPick::Done);
            }
            Draft::Record { fields, required, entries, open: true, .. } => {
                for field in fields.iter() {
                    if !entries.iter().any(|(name, _)| *name == field.name) {
                        add(
                            format!("add field {}", field.name),
                            BuilderPick::AddField(field.name.to_string()),
                        );
                    }
                }
                if required.iter().all(|field| entries.iter().any(|(name, _)| name == field)) {
                    add("finish".to_string(), BuilderPick::Done);
                }
            }
            Draft::Object(object) if object.open => {
                if object.pending_key {
                    if object.kind == ObjectKind::Map {
                        add(InputKind::Text.label(), BuilderPick::Input(InputKind::Text));
                    } else {
                        for name in self.prior_fields() {
                            if !object.has_key(&name) {
                                add(name.clone(), BuilderPick::ObjectKey(name));
                            }
                        }
                        let fresh = object.fresh_name();
                        add(fresh.clone(), BuilderPick::ObjectKey(fresh));
                        add(InputKind::Name.label(), BuilderPick::Input(InputKind::Name));
                    }
                } else {
                    let label = if object.kind == ObjectKind::Map { "add entry" } else { "add field" };
                    add(label.to_string(), BuilderPick::AddEntry);
                    add("finish".to_string(), BuilderPick::Done);
                }
            }
            Draft::Entry(entry) if entry.open => {
                if entry.pending_name
                    && matches!(entry.kind, declaration::Kind::History | declaration::Kind::Persistence)
                {
                    for name in self.local_names() {
                        add(name.clone(), BuilderPick::EntryName(name));
                    }
                } else {
                    for choice in entry.choices() {
                        add(choice.label, choice.pick);
                    }
                }
                if !entry.pending_name && entry.kind == declaration::Kind::Binding && entry.value.is_none() {
                    for member in self.editor.document().contract.iter().flat_map(|contract| &contract.data) {
                        add(member.name.clone(), BuilderPick::DataMember(member.name.clone()));
                    }
                }
            }
            Draft::MemberCall { name, arguments, open: true } => {
                if let Some(member) = self
                    .editor
                    .document()
                    .contract
                    .iter()
                    .flat_map(|contract| &contract.data)
                    .find(|member| member.name == *name)
                {
                    for param in &member.params {
                        if !arguments.iter().any(|(name, _)| **name == param.name) {
                            add(
                                format!("add argument {}", param.name),
                                BuilderPick::AddMemberArgument(param.name.clone()),
                            );
                        }
                    }
                }
                add("finish call".to_string(), BuilderPick::Done);
            }
            Draft::Declarations { open: true, .. } => {
                add("add entry".to_string(), BuilderPick::AddDeclaration);
                for ty in [
                    Type::Boolean,
                    Type::Number,
                    Type::Text,
                    Type::Length,
                    Type::Duration,
                    Type::Angle,
                    Type::Color,
                ] {
                    add(format!("add {ty} state"), BuilderPick::AddState(ty));
                }
                add("finish".to_string(), BuilderPick::Done);
            }
            _ => {}
        }
        out
    }

    fn seed(&self, expected: &Type, constant: bool) -> Result<Value, Rejection> {
        self.seeds(expected, constant, false)
            .into_iter()
            .next()
            .ok_or_else(|| Rejection::new("This part has no supported completion."))
    }

    fn seeds(&self, expected: &Type, constant: bool, root: bool) -> Vec<Value> {
        let mut out = self.simple_seeds(expected, constant, root);
        // A witness only proves that the draft can be completed. It is not
        // an atom offered to the author: required fields still need answers.
        for record in self.record_types(expected, 0) {
            if let Some(value) = crate::types::zero_value(&record, &self.context.types)
                .and_then(|zero| crate::syntax::document_zero(&zero))
            {
                out.push(value);
            }
        }
        out
    }

    fn simple_seeds(&self, expected: &Type, constant: bool, root: bool) -> Vec<Value> {
        let mut out = self.atoms(expected, constant, root);
        for kind in self.kinds(expected, 0) {
            out.extend(facet::samples(&self.input(kind)));
        }
        // Native zero values are completion witnesses, never authored choices.
        // Their document producer also handles types without literal syntax.
        if let Some(value) = crate::types::zero_value(expected, &self.context.types)
            .and_then(|zero| crate::syntax::document_zero(&zero))
            && !out.contains(&value)
        {
            out.push(value);
        }
        out
    }

    fn record_types(&self, ty: &Type, depth: u32) -> Vec<Type> {
        if depth > 32 {
            return Vec::new();
        }
        match self.context.expand(ty, depth) {
            record @ Type::Record(_) => vec![record],
            Type::Optional(inner) => self.record_types(&inner, depth + 1),
            Type::Union(members) => {
                members.iter().flat_map(|member| self.record_types(member, depth + 1)).collect()
            }
            _ => Vec::new(),
        }
    }

    fn list_element(&self, ty: &Type, depth: u32) -> Option<Type> {
        if depth > 32 {
            return None;
        }
        match self.context.expand(ty, depth) {
            Type::Any => Some(Type::Any),
            Type::Action => Some(Type::Action),
            Type::List(element) => Some(*element),
            Type::Optional(inner) => self.list_element(&inner, depth + 1),
            Type::Union(members) => members.iter().find_map(|member| self.list_element(member, depth + 1)),
            _ => None,
        }
    }

    fn object_types(&self, ty: &Type, depth: u32) -> Vec<Type> {
        if depth > 32 {
            return Vec::new();
        }
        match self.context.expand(ty, depth) {
            object @ (Type::Map(_) | Type::Any) => vec![object],
            Type::Optional(inner) => self.object_types(&inner, depth + 1),
            Type::Union(members) => {
                members.iter().flat_map(|member| self.object_types(member, depth + 1)).collect()
            }
            _ => Vec::new(),
        }
    }

    fn prior_fields(&self) -> Vec<String> {
        let Some(cursor) = self.draft.cursor() else { return Vec::new() };
        let mut names = Vec::new();
        let mut add = |value: Value, draft: &Draft, path: &[usize]| {
            object::joined_fields(&value, draft, path, &mut names)
        };
        for (depth, index) in cursor.path.iter().enumerate() {
            let Some(child) = self.draft.at(&cursor.path[..=depth]) else { continue };
            let rest = &cursor.path[depth + 1..];
            match self.draft.at(&cursor.path[..depth]) {
                Some(Draft::List { items, .. }) => {
                    for item in items.iter().take(*index) {
                        add(item.value(false), child, rest);
                    }
                }
                Some(Draft::Conditional { then, .. }) if *index == 2 => add(then.value(false), child, rest),
                Some(Draft::Match(matched)) => {
                    for prior in matched.earlier_bodies(*index) {
                        add(prior, child, rest);
                    }
                }
                Some(Draft::Object(object)) if object.kind == ObjectKind::Map => {
                    for (_, value) in object.entries.iter().take(*index) {
                        add(value.value(false), child, rest);
                    }
                }
                _ => {}
            }
        }
        names
    }

    fn atoms(&self, expected: &Type, constant: bool, root: bool) -> Vec<Value> {
        let mut out = Vec::new();
        if root && let Ok(line) = self.line() {
            for candidate in facet::candidates(&self.editor, line) {
                match candidate {
                    facet::Candidate::Value(value) => out.push(value),
                    facet::Candidate::Input(_) => {}
                }
            }
        }
        self.type_atoms(expected, &mut out, 0);
        if *expected == Type::Any
            && let Some(frame) = &self.frame
            && let Some(compared) = frame.compared_type()
        {
            self.type_atoms(compared, &mut out, 0);
        }
        for binding in &self.context.bindings {
            let token = matches!(binding.value.as_node(), Some(Node::Variable { .. }));
            if (!constant || token) && assignable(&binding.ty, expected, &self.context.types) {
                out.push(binding.value.clone());
            }
        }
        if root {
            out.retain(|value| !value.is_none());
        }
        let mut unique = Vec::new();
        for value in out {
            if !unique.contains(&value) {
                unique.push(value);
            }
        }
        unique
    }

    fn type_atoms(&self, ty: &Type, out: &mut Vec<Value>, depth: u32) {
        if depth > 32 {
            return;
        }
        match self.context.expand(ty, depth) {
            Type::Boolean => out.extend([Value::Boolean(true), Value::Boolean(false)]),
            Type::None => out.push(Value::None),
            Type::Any => out.extend([
                Value::None,
                Value::Boolean(true),
                Value::Boolean(false),
                Value::list(Vec::new()),
                Value::record(crate::value::Record::new()),
            ]),
            Type::Symbols(members) => out.extend(members.iter().cloned().map(Value::Symbol)),
            Type::Optional(inner) => {
                self.type_atoms(&inner, out, depth + 1);
                out.push(Value::None);
            }
            Type::Union(members) => {
                for member in members.iter() {
                    self.type_atoms(member, out, depth + 1);
                }
            }
            Type::List(_) => out.push(Value::list(Vec::new())),
            Type::Map(_) => out.push(Value::record(crate::value::Record::new())),
            Type::Action => out.push(expr(Node::Focus { thing: Value::None })),
            _ => {}
        }
    }

    fn kinds(&self, ty: &Type, depth: u32) -> Vec<InputKind> {
        if depth > 32 {
            return Vec::new();
        }
        let kind = match self.context.expand(ty, depth) {
            Type::Any => {
                return vec![
                    InputKind::Text,
                    InputKind::Number,
                    InputKind::Length,
                    InputKind::Duration,
                    InputKind::Angle,
                    InputKind::Color,
                    InputKind::Fraction,
                    InputKind::Symbol,
                    InputKind::Path,
                ];
            }
            Type::Text => InputKind::Text,
            Type::Number => InputKind::Number,
            Type::Length => InputKind::Length,
            Type::Duration => InputKind::Duration,
            Type::Angle => InputKind::Angle,
            Type::Color => InputKind::Color,
            Type::Flex => InputKind::Fraction,
            Type::Symbol => InputKind::Symbol,
            Type::Path => InputKind::Path,
            Type::Optional(inner) => return self.kinds(&inner, depth + 1),
            Type::Union(members) => {
                let mut out = Vec::new();
                for member in members.iter() {
                    for kind in self.kinds(member, depth + 1) {
                        if !out.contains(&kind) {
                            out.push(kind);
                        }
                    }
                }
                return out;
            }
            _ => return Vec::new(),
        };
        vec![kind]
    }

    fn type_symbol_scope(&self, cursor: &Cursor) -> Vec<Rc<str>> {
        let mut occupied = Vec::new();
        for depth in (0..cursor.path.len()).rev() {
            match self.draft.at(&cursor.path[..depth]) {
                Some(Draft::Type(ty)) if ty.form == TypeForm::Union => {
                    for (i, part) in ty.parts.iter().enumerate() {
                        if i != cursor.path[depth] {
                            for value in part.authored_type_members() {
                                occupied.extend(crate::check::query::written_symbol_names(
                                    &value,
                                    &self.context.types,
                                ));
                            }
                        }
                    }
                }
                Some(Draft::Type(ty)) if ty.form == TypeForm::Optional => {}
                _ => break,
            }
        }
        occupied
    }

    fn fresh_type_symbol(&self, cursor: &Cursor) -> String {
        let occupied = self.type_symbol_scope(cursor);
        let mut n = 1;
        while occupied.iter().any(|name| **name == format!("symbol-{n}")) {
            n += 1;
        }
        format!("symbol-{n}")
    }

    fn type_seeds(&self, cursor: &Cursor, seed: Option<&Value>) -> Vec<Value> {
        let mut out = Vec::new();
        if let Some(seed) = seed {
            out.push(seed.clone());
        }
        out.extend(crate::check::query::written_type_atoms(self.editor.document(), &self.context.types));
        let mut symbols = Vec::new();
        if let Some(seed) = seed {
            symbols.extend(crate::check::query::written_symbol_names(seed, &self.context.types));
        }
        let occupied = self.type_symbol_scope(cursor);
        let mut n = 1;
        for _ in 0..2 {
            while occupied.iter().any(|name| **name == format!("symbol-{n}")) {
                n += 1;
            }
            symbols.push(format!("symbol-{n}").into());
            n += 1;
        }
        out.extend(symbols.into_iter().map(|name| expr(Node::TSymbol { name })));
        let mut unique = Vec::new();
        for value in out {
            if !unique.contains(&value) {
                unique.push(value);
            }
        }
        unique
    }

    fn judge_type(&self, draft: &Draft) -> Result<(), Rejection> {
        let mut candidate = self.clone();
        candidate.draft = draft.clone();
        candidate.prepare_declarations();
        let value = candidate.draft.value(true);
        if self.target.format(&value).is_none() {
            return Err(Rejection::new("This type cannot be written at its source site."));
        }
        self.editor.judge(&self.command(value)?)
    }

    /// A concrete answer may invalidate an unanswered sibling's private
    /// witness. Only those holes may change; authored nodes stay intact.
    /// Every replacement still proves the complete native destination.
    fn prepare_type(&mut self, answered: &[usize]) -> Result<(), Rejection> {
        let Err(rejection) = self.judge_type(&self.draft) else { return Ok(()) };
        for path in self.draft.type_holes().into_iter().filter(|path| !path.starts_with(answered)) {
            let Some(Draft::TypeHole(seed)) = self.draft.at(&path) else { continue };
            for next_seed in self.type_seeds(&Cursor { path: path.clone() }, Some(seed)) {
                if next_seed == *seed {
                    continue;
                }
                let mut next = self.draft.clone();
                if let Some(Draft::TypeHole(seed)) = next.at_mut(&path) {
                    *seed = next_seed;
                }
                if self.judge_type(&next).is_ok() {
                    self.draft = next;
                    return Ok(());
                }
            }
        }
        Err(rejection)
    }

    fn replacement(&self, node: &Draft, pick: &BuilderPick) -> Result<Draft, Rejection> {
        let unsupported = || Rejection::new("This answer cannot complete the current part.");
        if let Draft::TypeHole(seed) = node {
            return match pick {
                BuilderPick::Type(value) => Ok(Draft::Value(value.clone())),
                BuilderPick::InferType => Ok(Draft::InferredType),
                BuilderPick::TypeConstructor(form) => {
                    let cursor = self.draft.cursor().ok_or_else(unsupported)?;
                    let mut tried = Vec::new();
                    let generated_name = self.fresh_type_symbol(&cursor);
                    self.type_seeds(&cursor, Some(seed))
                        .into_iter()
                        .map(|seed| Draft::Type(TypeDraft::new(*form, seed, generated_name.clone())))
                        .filter(|draft| {
                            let value = draft.value(true);
                            if tried.contains(&value) {
                                false
                            } else {
                                tried.push(value);
                                true
                            }
                        })
                        .find(|draft| self.replaced(&cursor, draft.clone()).is_ok())
                        .ok_or_else(unsupported)
                }
                _ => Err(unsupported()),
            };
        }
        if let Draft::Type(ty) = node {
            if let BuilderPick::TypeName(name) = pick {
                return ty.enter(name);
            }
            let mut next = ty.choose(pick)?;
            if matches!(pick, BuilderPick::AddType) {
                let cursor = self.draft.cursor().ok_or_else(unsupported)?;
                for seed in self.type_seeds(&cursor, None) {
                    if let Some(last) = next.parts.last_mut() {
                        *last = Draft::TypeHole(seed);
                    }
                    if self.replaced(&cursor, Draft::Type(next.clone())).is_ok() {
                        return Ok(Draft::Type(next));
                    }
                }
                return Err(unsupported());
            }
            return Ok(Draft::Type(next));
        }
        if let Draft::Hole { expected, seed, constant, test, callbacks, .. } = node {
            let hole =
                |ty: Type| self.seed(&ty, *constant).map(|seed| Draft::hole(ty, seed, *constant, false));
            return Ok(match pick {
                BuilderPick::Value(value) => Draft::Value(value.clone()),
                BuilderPick::TextTemplate => Draft::Text(TextTemplate::new(*constant)),
                BuilderPick::Match(form) => {
                    Draft::Match(MatchDraft::new(*form, expected.clone(), seed.clone(), *constant))
                }
                BuilderPick::Lambda(index) => {
                    let callback = callbacks.get(*index).ok_or_else(unsupported)?;
                    Draft::Lambda {
                        params: callback.params.clone(),
                        body: Box::new(Draft::hole(
                            callback.result.clone().unwrap_or(Type::Any),
                            callback.seed.clone(),
                            *constant,
                            false,
                        )),
                    }
                }
                BuilderPick::Unary(op, ty) => {
                    let operand = hole(ty.clone())?.fixed();
                    Draft::Unary(*op, Box::new(if *test { operand.test() } else { operand }))
                }
                BuilderPick::Binary(op, left_ty, right_ty) => {
                    let operand = |ty: &Type| {
                        // Direct references retain their declared type where
                        // an empty literal or none is a narrower witness.
                        let seed = self
                            .context
                            .bindings
                            .iter()
                            .find(|binding| binding.ty == *ty)
                            .map(|binding| binding.value.clone())
                            .map(Ok)
                            .unwrap_or_else(|| self.seed(ty, *constant))?;
                        Ok::<_, Rejection>(Draft::hole(ty.clone(), seed, *constant, false).fixed())
                    };
                    let (left, right) = (operand(left_ty)?, operand(right_ty)?);
                    let tests = *test && matches!(op, BinaryOp::And | BinaryOp::Or);
                    Draft::Binary(
                        *op,
                        Box::new(if tests { left.test() } else { left }),
                        Box::new(if tests { right.test() } else { right }),
                    )
                }
                BuilderPick::Conditional => Draft::Conditional {
                    test: Box::new(hole(Type::Boolean)?.test()),
                    then: Box::new(Draft::hole(expected.clone(), seed.clone(), *constant, false)),
                    otherwise: Box::new(Draft::hole(expected.clone(), seed.clone(), *constant, false)),
                    action: *expected == Type::Action,
                },
                BuilderPick::SetState(name) => {
                    let binding = self.binding(name)?;
                    let ty = self.context.writable.get(&binding.label).ok_or_else(unsupported)?;
                    Draft::Set(binding.value.clone(), Box::new(hole(ty.clone())?))
                }
                BuilderPick::SetTarget(target) => {
                    let binding =
                        self.context.bindings.iter().find(|b| b.value == *target).ok_or_else(unsupported)?;
                    let ty = self.context.writable.get(&binding.label).ok_or_else(unsupported)?;
                    Draft::Set(target.clone(), Box::new(hole(ty.clone())?))
                }
                BuilderPick::ToggleTarget(target) => {
                    Draft::Value(expr(Node::Toggle { target: target.clone(), item: None }))
                }
                BuilderPick::IncrementTarget(target) => {
                    Draft::Value(expr(Node::Increment { target: target.clone(), by: None }))
                }
                BuilderPick::ToggleState(name) => {
                    Draft::Value(expr(Node::Toggle { target: self.binding(name)?.value.clone(), item: None }))
                }
                BuilderPick::IncrementState(name) => Draft::Value(expr(Node::Increment {
                    target: self.binding(name)?.value.clone(),
                    by: None,
                })),
                BuilderPick::Invoke(name) => {
                    let member = self
                        .editor
                        .document()
                        .contract
                        .iter()
                        .flat_map(|c| &c.actions)
                        .find(|member| member.name == *name)
                        .ok_or_else(unsupported)?;
                    let mut arguments = Vec::new();
                    for parameter in &member.params {
                        let ty = crate::types::lower::lower(
                            &parameter.ty,
                            crate::types::lower::NameContext::Package,
                        )
                        .map_err(|_| unsupported())?;
                        arguments.push((Rc::from(parameter.name.as_str()), hole(ty)?));
                    }
                    Draft::Invoke(name.clone(), arguments)
                }
                BuilderPick::List => {
                    let element = self.list_element(expected, 0).ok_or_else(unsupported)?;
                    let first =
                        Draft::hole(element.clone(), self.seed(&element, *constant)?, *constant, false);
                    Draft::List { items: vec![first], element, constant: *constant, open: true }
                }
                BuilderPick::Record(record) => {
                    let Type::Record(fields) = record else { return Err(unsupported()) };
                    let witness = self
                        .seeds(record, *constant, false)
                        .into_iter()
                        .find(|value| matches!(value, Value::Record(_)))
                        .or_else(|| matches!(seed, Value::Record(_)).then(|| seed.clone()))
                        .ok_or_else(unsupported)?;
                    let required = fields
                        .iter()
                        .filter(|field| !field.ty.is_optional_in(&self.context.types))
                        .map(|field| field.name.clone())
                        .collect::<Vec<_>>()
                        .into();
                    Draft::Record {
                        fields: fields.clone(),
                        required,
                        entries: Vec::new(),
                        witness,
                        constant: *constant,
                        open: true,
                    }
                }
                BuilderPick::Object(ty) => {
                    let (kind, element) = match ty {
                        Type::Map(inner) => (ObjectKind::Map, *inner.clone()),
                        Type::Any => (ObjectKind::Record, Type::Any),
                        _ => return Err(unsupported()),
                    };
                    let witness = self.seed(&element, *constant)?;
                    let mut object = Object::new(kind, element, witness, *constant);
                    if kind == ObjectKind::Record
                        && matches!(seed, Value::Record(_))
                        && let Some(binding) =
                            self.query_scope(Some(seed)).ok().and_then(|scope| scope.current)
                    {
                        object.inherit_record(&binding.value, &binding.ty);
                    }
                    Draft::Object(object)
                }
                _ => return Err(unsupported()),
            });
        }
        match (node, pick) {
            (Draft::Match(matched), pick) => {
                let cursor = self.draft.cursor().ok_or_else(unsupported)?;
                let state = self.match_state(matched, &cursor.path)?;
                let shape = match matched.form {
                    MatchForm::Tuple => Some(Shape::Tuple(state.types)),
                    MatchForm::Subject => state.types.into_iter().next().map(Shape::One),
                    MatchForm::Guard => None,
                };
                let next = self.checked_match(matched.choose(pick, shape)?, &cursor.path)?;
                Ok(Draft::Match(next))
            }
            (Draft::Text(template), BuilderPick::AddText) if !template.pending_literal => {
                let mut next = template.clone();
                next.pending_literal = true;
                Ok(Draft::Text(next))
            }
            (Draft::Text(template), BuilderPick::AddTextExpression) if !template.pending_literal => {
                Ok(Draft::Text(template.with_expression(Draft::hole(
                    Type::Any,
                    Value::None,
                    template.constant,
                    false,
                ))))
            }
            (Draft::Text(template), BuilderPick::Done) if !template.pending_literal => {
                let mut next = template.clone();
                next.open = false;
                Ok(Draft::Text(next))
            }
            (Draft::Object(object), BuilderPick::ObjectKey(key)) => Ok(Draft::Object(object.with_key(key)?)),
            (Draft::Object(object), BuilderPick::AddEntry) if !object.pending_key => {
                let mut next = object.clone();
                next.pending_key = true;
                Ok(Draft::Object(next))
            }
            (Draft::Object(object), BuilderPick::Done) if !object.pending_key => {
                let mut next = object.clone();
                next.open = false;
                Ok(Draft::Object(next))
            }
            (Draft::List { items, element, constant, .. }, BuilderPick::AddItem) => {
                let mut items = items.clone();
                items.push(Draft::hole(element.clone(), self.seed(element, *constant)?, *constant, false));
                Ok(Draft::List { items, element: element.clone(), constant: *constant, open: true })
            }
            (Draft::List { items, element, constant, .. }, BuilderPick::Done) => Ok(Draft::List {
                items: items.clone(),
                element: element.clone(),
                constant: *constant,
                open: false,
            }),
            (
                Draft::Record { fields, required, entries, witness, constant, .. },
                BuilderPick::AddField(name),
            ) => {
                let field = fields.iter().find(|field| &*field.name == name).ok_or_else(unsupported)?;
                if entries.iter().any(|(found, _)| found == &field.name) {
                    return Err(unsupported());
                }
                let seed = match witness {
                    Value::Record(record) => record.get(&field.name).cloned(),
                    _ => None,
                }
                .map(Ok)
                .unwrap_or_else(|| self.seed(&field.ty, *constant))?;
                let mut entries = entries.clone();
                entries.push((field.name.clone(), Draft::hole(field.ty.clone(), seed, *constant, false)));
                Ok(Draft::Record {
                    fields: fields.clone(),
                    required: required.clone(),
                    entries,
                    witness: witness.clone(),
                    constant: *constant,
                    open: true,
                })
            }
            (Draft::Record { fields, required, entries, witness, constant, .. }, BuilderPick::Done) => {
                if required.iter().any(|field| !entries.iter().any(|(name, _)| name == field)) {
                    return Err(unsupported());
                }
                Ok(Draft::Record {
                    fields: fields.clone(),
                    required: required.clone(),
                    entries: entries.clone(),
                    witness: witness.clone(),
                    constant: *constant,
                    open: false,
                })
            }
            (Draft::Entry(entry), BuilderPick::EntryRange | BuilderPick::EntryKey) => {
                let mut next = entry.clone();
                next.pending_text = Some(if matches!(pick, BuilderPick::EntryRange) {
                    declaration::TextPart::Range
                } else {
                    declaration::TextPart::Key
                });
                Ok(Draft::Entry(next))
            }
            (Draft::Entry(entry), BuilderPick::EntryPayload) if entry.kind == declaration::Kind::Event => {
                let mut next = entry.clone();
                next.typed = true;
                next.ty = Box::new(Draft::TypeHole(expr(Node::TRecord { fields: Vec::new() })));
                Ok(Draft::Entry(next))
            }
            (Draft::Entry(entry), BuilderPick::DataMember(name))
                if entry.kind == declaration::Kind::Binding =>
            {
                let arguments = self.data_arguments(name, false)?;
                let mut next = entry.clone();
                next.value = Some(Box::new(Draft::MemberCall { name: name.clone(), arguments, open: true }));
                Ok(Draft::Entry(next))
            }
            (Draft::MemberCall { name, arguments, .. }, BuilderPick::AddMemberArgument(param)) => {
                let mut next = arguments.clone();
                let value = self
                    .data_arguments(name, true)?
                    .into_iter()
                    .find(|(name, _)| &**name == param)
                    .ok_or_else(unsupported)?;
                next.push(value);
                Ok(Draft::MemberCall { name: name.clone(), arguments: next, open: true })
            }
            (Draft::MemberCall { name, arguments, .. }, BuilderPick::Done) => {
                Ok(Draft::MemberCall { name: name.clone(), arguments: arguments.clone(), open: false })
            }
            (Draft::Entry(entry), BuilderPick::EntryName(name)) => Ok(Draft::Entry(entry.enter(name)?)),
            (Draft::Entry(entry), BuilderPick::EntryDefault) if entry.value.is_none() => {
                let ty = if matches!(&*entry.ty, Draft::InferredType) {
                    Type::Any
                } else {
                    crate::types::lower::lower_param(
                        &entry.ty.value(true),
                        crate::types::lower::NameContext::Package,
                    )
                    .map_err(|_| unsupported())?
                    .ty
                };
                let constant = entry.kind == declaration::Kind::Parameter;
                let seed = entry.witness.clone().ok_or_else(unsupported)?;
                let mut next = entry.clone();
                next.value = Some(Box::new(Draft::hole(ty, seed, constant, false)));
                Ok(Draft::Entry(next))
            }
            (Draft::Entry(entry), BuilderPick::Done)
                if !entry.pending_name && entry.pending_text.is_none() =>
            {
                let mut next = entry.clone();
                next.open = false;
                Ok(Draft::Entry(next))
            }
            (
                Draft::Declarations { entries, events, additions, .. },
                pick @ (BuilderPick::AddState(_) | BuilderPick::AddDeclaration),
            ) => {
                let kind = declaration::Kind::of(&self.line()?.key).ok_or_else(unsupported)?;
                let mut n = 1;
                let name = loop {
                    let name = format!("{}{n}", kind.prefix());
                    if !self.context.used_names.contains(&name)
                        && !additions
                            .iter()
                            .any(|draft| matches!(draft, Draft::Entry(entry) if entry.name == name))
                    {
                        break name;
                    }
                    n += 1;
                };
                let entry = if let BuilderPick::AddState(ty) = pick {
                    if kind != declaration::Kind::Local {
                        return Err(unsupported());
                    }
                    declaration::Entry::legacy(
                        name,
                        ty.clone(),
                        Draft::hole(ty.clone(), self.seed(ty, false)?, false, false),
                    )
                } else {
                    let name = if matches!(kind, declaration::Kind::History | declaration::Kind::Persistence)
                    {
                        self.local_names()
                            .into_iter()
                            .find(|name| {
                                !entries.iter().any(|entry| &*entry.name == name)
                                    && !additions.iter().any(
                                        |draft| matches!(draft, Draft::Entry(entry) if entry.name == *name),
                                    )
                            })
                            .ok_or_else(unsupported)?
                    } else {
                        name
                    };
                    declaration::Entry::new(kind, name)
                };
                let mut additions = additions.clone();
                additions.push(Draft::Entry(entry));
                Ok(Draft::Declarations {
                    entries: entries.clone(),
                    events: events.clone(),
                    additions,
                    open: true,
                })
            }
            (Draft::Declarations { entries, events, additions, .. }, BuilderPick::Done) => {
                Ok(Draft::Declarations {
                    entries: entries.clone(),
                    events: events.clone(),
                    additions: additions.clone(),
                    open: false,
                })
            }
            _ => Err(unsupported()),
        }
    }

    fn local_names(&self) -> Vec<String> {
        self.line()
            .ok()
            .and_then(|line| tree::thing(self.editor.document(), &line.thing))
            .and_then(|thing| thing.property("state.local"))
            .and_then(|member| member.value.as_node())
            .and_then(|node| match node {
                Node::Declarations { entries } => {
                    Some(entries.iter().map(|entry| entry.name.to_string()).collect())
                }
                _ => None,
            })
            .unwrap_or_default()
    }

    fn data_arguments(&self, name: &str, optional: bool) -> Result<Vec<(Rc<str>, Draft)>, Rejection> {
        let member = self
            .editor
            .document()
            .contract
            .iter()
            .flat_map(|contract| &contract.data)
            .find(|member| member.name == name)
            .ok_or_else(|| Rejection::new("Choose a contract data member."))?;
        let mut arguments = Vec::new();
        for parameter in &member.params {
            let ty = crate::types::lower::lower(&parameter.ty, crate::types::lower::NameContext::Package)
                .map_err(|_| Rejection::new("The contract parameter has no supported type."))?;
            if optional || !ty.is_optional_in(&self.context.types) {
                let seed = self.seed(&ty, false)?;
                arguments.push((parameter.name.as_str().into(), Draft::hole(ty, seed, false, false)));
            }
        }
        Ok(arguments)
    }

    /// The effective draft line replaces its source line. Count other draft
    /// entries as well as other source owners, and omit only the entry whose
    /// generated key is being chosen (including an existing-entry replacement).
    fn persistence_keys(&self, current: usize) -> std::collections::BTreeSet<Rc<str>> {
        let own = self.line().ok().and_then(|line| tree::thing(self.editor.document(), &line.thing));
        let mut keys = std::collections::BTreeSet::new();
        for (_, source) in self.editor.document().source_trees() {
            for thing in &source.things {
                if own.is_some_and(|own| std::ptr::eq(thing, own)) {
                    continue;
                }
                if let Some(Node::Declarations { entries }) =
                    thing.property("state.persistence").and_then(|member| member.value.as_node())
                {
                    keys.extend(entries.iter().filter_map(|entry| entry.key.clone()));
                }
            }
        }
        if let Draft::Declarations { entries, additions, .. } = &self.draft {
            let replaced = additions
                .iter()
                .filter_map(|draft| match draft {
                    Draft::Entry(entry) => entry.position,
                    _ => None,
                })
                .collect::<std::collections::BTreeSet<_>>();
            keys.extend(
                entries
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| !replaced.contains(index))
                    .filter_map(|(_, entry)| entry.key.clone()),
            );
            keys.extend(additions.iter().enumerate().filter(|(index, _)| *index != current).filter_map(
                |(_, draft)| match draft {
                    Draft::Entry(entry) if entry.kind == declaration::Kind::Persistence => entry.key.clone(),
                    _ => None,
                },
            ));
        }
        keys
    }

    /// Find the smallest free suffix while keeping every candidate within the
    /// native key grammar. NAME is ASCII; char iteration also keeps an invalid
    /// source name from being split or silently transliterated into another key.
    fn persistence_key(name: &str, occupied: &std::collections::BTreeSet<Rc<str>>) -> Option<String> {
        if !crate::syntax::lexer::is_name(name) {
            return None;
        }
        let mut n = 1usize;
        loop {
            let suffix = if n == 1 { String::new() } else { format!("-{n}") };
            let mut prefix = String::new();
            for ch in name.chars() {
                if !crate::check::persistence_key_ok(&format!("{prefix}{ch}{suffix}")) {
                    break;
                }
                prefix.push(ch);
            }
            if prefix.is_empty() {
                return None;
            }
            let candidate = format!("{prefix}{suffix}");
            if !occupied.contains(candidate.as_str()) {
                return Some(candidate);
            }
            n = n.checked_add(1)?;
        }
    }

    fn prepare_declarations(&mut self) {
        let Draft::Declarations { additions, .. } = &self.draft else { return };
        let mut prepared = additions.clone();
        let mut alternatives = Vec::new();
        for (index, draft) in prepared.iter_mut().enumerate() {
            let Draft::Entry(entry) = draft else { continue };
            if !entry.open || entry.value.is_some() {
                continue;
            }
            match entry.kind {
                declaration::Kind::Binding => {
                    entry.provisional_default = true;
                    entry.witness =
                        self.editor.document().contract.iter().flat_map(|contract| &contract.data).find_map(
                            |member| {
                                self.data_arguments(&member.name, false).ok().map(|arguments| {
                                    Draft::MemberCall { name: member.name.clone(), arguments, open: false }
                                        .value(true)
                                })
                            },
                        );
                }
                declaration::Kind::Persistence => {
                    if entry.key_generated
                        && let Some(candidate) =
                            Self::persistence_key(&entry.name, &self.persistence_keys(index))
                    {
                        // Only the generated initial key is selected here. An explicit
                        // text answer is checked by the native uniqueness rule.
                        entry.key = Some(candidate.into());
                    }
                }
                declaration::Kind::Event | declaration::Kind::History => {}
                _ => {
                    let ty = if matches!(&*entry.ty, Draft::InferredType) {
                        Type::Any
                    } else {
                        let Ok(parameter) = crate::types::lower::lower_param(
                            &entry.ty.value(true),
                            crate::types::lower::NameContext::Package,
                        ) else {
                            continue;
                        };
                        parameter.ty
                    };
                    let optional = ty.is_optional_in(&self.context.types);
                    entry.provisional_default = matches!(&*entry.ty, Draft::InferredType)
                        || !optional
                        || matches!(entry.kind, declaration::Kind::Derived | declaration::Kind::Local);
                    let mut seeds = self.seeds(&ty, entry.kind == declaration::Kind::Parameter, false);
                    if let Some(range) = &entry.range {
                        seeds = crate::check::query::parameter_literal_seeds(range, &seeds);
                    }
                    let seeds = seeds
                        .into_iter()
                        .filter(|value| {
                            !matches!(value, Value::None)
                                && (!(entry.kind == declaration::Kind::Local
                                    && matches!(&*entry.ty, Draft::InferredType))
                                    || crate::check::query::scalar_initializer(value))
                        })
                        .collect::<Vec<_>>();
                    entry.witness = seeds.first().cloned();
                    alternatives.push((index, seeds));
                }
            }
        }
        if let Draft::Declarations { additions, .. } = &mut self.draft {
            *additions = prepared;
        }
        let existing_entry = matches!(&self.draft, Draft::Declarations { additions, .. }
            if additions.iter().any(|draft| matches!(draft, Draft::Entry(entry) if entry.position.is_some())));
        if !existing_entry || alternatives.is_empty() {
            return;
        }
        if self.command(self.draft.value(true)).is_ok_and(|command| self.editor.judge(&command).is_ok()) {
            return;
        }
        for (index, seeds) in alternatives {
            for seed in seeds {
                let mut next = self.draft.clone();
                if let Draft::Declarations { additions, .. } = &mut next
                    && let Some(Draft::Entry(entry)) = additions.get_mut(index)
                {
                    entry.witness = Some(seed);
                }
                if self.command(next.value(true)).is_ok_and(|command| self.editor.judge(&command).is_ok()) {
                    self.draft = next;
                    return;
                }
            }
        }
    }

    fn binding(&self, name: &str) -> Result<&BuilderBinding, Rejection> {
        self.context.bindings.iter().find(|binding| matches!(binding.value.as_node(), Some(Node::Var { name: found }) if &**found == name))
            .ok_or_else(|| Rejection::new("The state is not visible here."))
    }
}

impl ValueBuilder {
    fn match_state(
        &self,
        matched: &MatchDraft,
        cursor: &[usize],
    ) -> Result<crate::check::query::MatchState, Rejection> {
        let (value, path) = self.project(cursor, Some(matched.value(true)))?;
        let outcome = self.editor.run(&self.command(value)?)?;
        let document = outcome.document.as_ref().unwrap_or(self.editor.document());
        let authored = expr(Node::Match { subject: matched.subject(true), arms: matched.arms(true) });
        crate::check::query::match_state(
            document,
            &self.editor.context,
            &self.line()?.thing.identity(),
            &self.line()?.key,
            &path,
            &authored,
            false,
        )
        .ok_or_else(|| Rejection::new("This match has no unambiguous native context."))
    }
    fn checked_match(&self, mut matched: MatchDraft, cursor: &[usize]) -> Result<MatchDraft, Rejection> {
        let state = self.match_state(&matched, cursor)?;
        if !state.valid {
            return Err(Rejection::new("This pattern is incompatible or unreachable."));
        }
        matched.fallback_needed = !state.exhaustive;
        Ok(matched)
    }
}
