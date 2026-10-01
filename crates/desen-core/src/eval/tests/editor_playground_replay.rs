//! The existing self-build plan, driven solely by displayed typed choices.
//!
//! The replay is long. `DESEN_REPLAY_FROM=N` applies the acts before the
//! N-th directly, with the original values, and replays the rest with typed
//! choices, so a failing act can be reached and fixed without the wait.

use super::editor_replay::*;
use crate::editor::KeyDraft;
use crate::editor::{Callable, MatchPatternForm, Target, ValueForm};
use crate::syntax::node::{DeclEntry, MatchSubject, NameOrHole, Node, expr};
use crate::syntax::parse_value;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

#[allow(dead_code)]
#[path = "../../../../desen-shell-web/tests/playground_rebuild/notes.rs"]
mod notes;
#[allow(dead_code)]
#[path = "../../../../desen-shell-web/tests/playground_rebuild/script.rs"]
mod script;
#[allow(dead_code)]
#[path = "../../../../desen-shell-web/tests/playground_rebuild/ui.rs"]
mod ui;

fn scoped(value: &Value, bindings: &[(Rc<str>, Rc<str>)], next: &mut Option<usize>) -> Value {
    let Some(node) = value.as_node() else {
        return match value {
            Value::List(items) => Value::list(items.iter().map(|v| scoped(v, bindings, next)).collect()),
            Value::Record(fields) => Value::record(
                fields.iter().map(|(key, v)| (key.clone(), scoped(v, bindings, next))).collect(),
            ),
            _ => value.clone(),
        };
    };
    let without = |names: &[Rc<str>]| {
        bindings.iter().filter(|(old, _)| !names.contains(old)).cloned().collect::<Vec<_>>()
    };
    let mapped = match node {
        Node::Var { name } => {
            let name = bindings
                .iter()
                .rev()
                .find(|(old, _)| old == name)
                .map_or_else(|| name.clone(), |(_, new)| new.clone());
            Node::Var { name }
        }
        Node::Lambda { params, body } => {
            let mut scope = without(params);
            let generated = if let Some(id) = next {
                let generated =
                    (0..params.len()).map(|i| Rc::from(format!("%lambda{id}:{i}"))).collect::<Vec<_>>();
                *id += 1;
                scope.extend(params.iter().cloned().zip(generated.iter().cloned()));
                generated
            } else {
                params.clone()
            };
            Node::Lambda { params: generated, body: scoped(body, &scope, next) }
        }
        Node::List { items } => {
            let mut scope = bindings.to_vec();
            let mut mapped = Vec::new();
            for item in items {
                mapped.push(scoped(item, &scope, next));
                if let Some(Node::Let { name, .. }) = item.as_node() {
                    scope.retain(|(old, _)| old != name);
                }
            }
            Node::List { items: mapped }
        }
        Node::Each { source, item, index, body } => {
            let names = [Some(item), index.as_ref()].into_iter().flatten().cloned().collect::<Vec<_>>();
            Node::Each {
                source: scoped(source, bindings, next),
                item: item.clone(),
                index: index.clone(),
                body: scoped(body, &without(&names), next),
            }
        }
        Node::Repeat { source, item, index, key } => {
            let names = [item.as_ref(), index.as_ref()].into_iter().flatten().cloned().collect::<Vec<_>>();
            Node::Repeat {
                source: scoped(source, bindings, next),
                item: item.clone(),
                index: index.clone(),
                key: key.as_ref().map(|value| scoped(value, &without(&names), next)),
            }
        }
        _ => crate::editor::test_map_children(node, &mut |child| scoped(child, bindings, next)),
    };
    expr(mapped)
}

fn renamed(value: &Value, bindings: &[(Rc<str>, Rc<str>)]) -> Value {
    scoped(value, bindings, &mut None)
}

impl Session {
    fn pick(&mut self, draft: &ValueDraft, pick: &Pick) -> ValueDraft {
        let before = format_package(self.editor.document());
        let choices = self.offered(&Query::ValuePart(draft.clone()));
        assert!(choices.iter().any(|choice| &choice.pick == pick), "{pick:?} not offered: {choices:?}");
        let next = self.editor.choose_value(draft, pick).unwrap();
        assert_eq!(format_package(self.editor.document()), before);
        next
    }

    fn expression(
        &mut self,
        mut draft: ValueDraft,
        value: &Value,
        bindings: &[(Rc<str>, Rc<str>)],
    ) -> ValueDraft {
        let value = renamed(value, bindings);
        let choices = self.offered(&Query::ValuePart(draft.clone()));
        if choices.iter().any(|choice| choice.pick == Pick::Value(value.clone())) {
            return self.pick(&draft, &Pick::Value(value));
        }
        if let Some(node) = value.as_node() {
            match node {
                Node::Binary { operator, left, right } => {
                    draft = self.pick(&draft, &Pick::Form(ValueForm::Binary(*operator)));
                    draft = self.expression(draft, left, &[]);
                    return self.expression(draft, right, &[]);
                }
                Node::Unary { operator, operand } => {
                    draft = self.pick(&draft, &Pick::Form(ValueForm::Unary(*operator)));
                    return self.expression(draft, operand, &[]);
                }
                Node::Cond { test, then, otherwise } => {
                    draft = self.pick(&draft, &Pick::Form(ValueForm::Conditional));
                    draft = self.expression(draft, test, &[]);
                    draft = self.expression(draft, then, &[]);
                    return self.expression(draft, otherwise, &[]);
                }
                Node::Call { function, args } => {
                    draft = self.pick(&draft, &Pick::Form(ValueForm::Call));
                    draft = self.pick(&draft, &Pick::Call(Callable::Function(function.to_string())));
                    for argument in args {
                        draft = self.part(&draft, C("add item"));
                        draft = self.expression(draft, argument, &[]);
                    }
                    return self.part(&draft, C("finish"));
                }
                Node::Apply { target, args } => {
                    draft = self.pick(&draft, &Pick::Form(ValueForm::Read));
                    let mut chain = Vec::new();
                    fn collect(value: &Value, chain: &mut Vec<Value>) {
                        if let Some(Node::Member { target, .. } | Node::StateOf { target, .. }) =
                            value.as_node()
                        {
                            collect(target, chain);
                        }
                        chain.push(value.clone());
                    }
                    collect(target, &mut chain);
                    let dynamic = if let Some(Node::ThingId { id }) = chain[0].as_node() {
                        draft = self.part(&draft, C("<thing id>"));
                        draft = self.expression(draft, id, &[]);
                        true
                    } else {
                        false
                    };
                    let last = chain.len() - 1;
                    for (index, value) in chain.into_iter().enumerate().skip(usize::from(dynamic)) {
                        draft = self.pick(
                            &draft,
                            &if index == last {
                                Pick::Call(Callable::Read(value))
                            } else {
                                Pick::Read(value)
                            },
                        );
                    }
                    for argument in args {
                        draft = self.part(&draft, C("add item"));
                        draft = self.expression(draft, argument, &[]);
                    }
                    return self.part(&draft, C("finish"));
                }
                Node::Match { subject, arms } => {
                    let form = match subject {
                        MatchSubject::Subject(_) => ValueForm::Match,
                        MatchSubject::Tuple(_) => ValueForm::TupleMatch,
                        MatchSubject::Guard => ValueForm::GuardMatch,
                    };
                    draft = self.pick(&draft, &Pick::Form(form));
                    match subject {
                        MatchSubject::Subject(value) => draft = self.expression(draft, value, &[]),
                        MatchSubject::Tuple(items) => {
                            for item in items {
                                draft = self.part(&draft, C("add item"));
                                draft = self.expression(draft, item, &[]);
                            }
                            draft = self.part(&draft, C("finish"));
                        }
                        MatchSubject::Guard => {}
                    }
                    for arm in arms {
                        draft = self.part(&draft, C("add item"));
                        draft = self.expression(draft, &arm.pattern, &[]);
                        draft = self.expression(draft, &arm.value, &[]);
                    }
                    return self.part(&draft, C("finish"));
                }
                Node::Alt { options } => {
                    draft =
                        self.pick(&draft, &Pick::Form(ValueForm::Pattern(MatchPatternForm::Alternatives)));
                    for option in options {
                        draft = self.part(&draft, C("add item"));
                        draft = self.expression(draft, option, &[]);
                    }
                    return self.part(&draft, C("finish"));
                }
                Node::Let { name, value } => {
                    draft = self.part(&draft, C("<let>"));
                    draft = self.part(&draft, N(name));
                    return self.expression(draft, value, &[]);
                }
                Node::Emit { event: NameOrHole::Name(name), payload } => {
                    draft = self.part(&draft, C("<emit>"));
                    draft = self.pick(&draft, &Pick::Name(name.to_string()));
                    return if let Some(payload) = payload {
                        draft = self.part(&draft, C("payload"));
                        self.expression(draft, payload, &[])
                    } else if self
                        .offered(&Query::ValuePart(draft.clone()))
                        .iter()
                        .any(|choice| choice.label == "without payload")
                    {
                        self.part(&draft, C("without payload"))
                    } else {
                        // An event without a payload type is closed already.
                        draft
                    };
                }
                Node::Lambda { params, body } => {
                    let form = if params.len() == 1 { ValueForm::Lambda } else { ValueForm::IndexedLambda };
                    draft = self.pick(&draft, &Pick::Form(form));
                    let generated = draft.open_lambda_parameters().expect("the opened lambda has parameters");
                    assert_eq!(params.len(), generated.len());
                    let binding: Vec<_> = params.iter().cloned().zip(generated).collect();
                    return self.expression(draft, body, &binding);
                }
                Node::List { items } => return self.list_expression(draft, items),
                Node::Record { entries } => return self.record_expression(draft, entries),
                Node::Text { parts } => {
                    draft = self.pick(&draft, &Pick::Form(ValueForm::Text));
                    for part in parts {
                        draft = self.part(&draft, C("add item"));
                        draft = self.expression(draft, part, &[]);
                    }
                    return self.part(&draft, C("finish"));
                }
                Node::Index { target, index } => {
                    draft = self.pick(&draft, &Pick::Form(ValueForm::Index));
                    draft = self.expression(draft, target, &[]);
                    return self.expression(draft, index, &[]);
                }
                Node::Set { target, value } => {
                    draft = self.part(&draft, C("<set>"));
                    draft = self.expression(draft, target, &[]);
                    return self.expression(draft, value, &[]);
                }
                Node::Toggle { target, item: None } => {
                    draft = self.part(&draft, C("<toggle>"));
                    return self.expression(draft, target, &[]);
                }
                Node::Increment { target, by } => {
                    draft = self.part(&draft, C("<increment>"));
                    draft = self.expression(draft, target, &[]);
                    return self.expression(
                        draft,
                        by.as_ref().expect("self-build uses explicit increments"),
                        &[],
                    );
                }
                Node::If { test, then, otherwise } => {
                    draft = self.part(&draft, C("<if>"));
                    draft = self.expression(draft, test, &[]);
                    draft = self.expression(draft, then, &[]);
                    if let Some(otherwise) = otherwise {
                        draft = self.part(&draft, C("else"));
                        draft = self.expression(draft, otherwise, &[]);
                    }
                    return self.part(&draft, C("finish"));
                }
                Node::Repeat { source, item, index, key } => {
                    draft = self.part(&draft, C("<repeat>"));
                    draft = self.expression(draft, source, &[]);
                    for (label, name) in [("item", item), ("index", index)] {
                        if let Some(name) = name {
                            draft = self.part(&draft, C(label));
                            draft = self.part(&draft, N(name));
                        }
                    }
                    if let Some(key) = key {
                        draft = self.part(&draft, C("key"));
                        draft = self.expression(draft, key, &[]);
                    }
                    return self.part(&draft, C("finish"));
                }
                Node::Declarations { entries } => {
                    draft = self.part(&draft, C("<declarations>"));
                    for entry in entries {
                        draft = self.part(&draft, C("add entry"));
                        draft = self.part(&draft, N(&entry.name));
                        if let Some(ty) = &entry.ty {
                            draft = self.expression(draft, ty, &[]);
                            if let Some(value) = &entry.value {
                                let offered = self.offered(&Query::ValuePart(draft.clone()));
                                if offered.iter().any(|c| c.pick == Pick::Form(ValueForm::InitialValue)) {
                                    draft = self.part(&draft, C("<value>"));
                                } else {
                                    assert!(
                                        draft.expected_type().is_some(),
                                        "the initializer is already active"
                                    );
                                }
                                draft = self.expression(draft, value, &[]);
                            } else {
                                draft = self.part(&draft, C("without initializer"));
                            }
                        } else {
                            draft = self.part(&draft, C("<inferred type>"));
                            draft = self.expression(draft, entry.value.as_ref().unwrap(), &[]);
                        }
                    }
                    return self.part(&draft, C("finish"));
                }
                Node::EventDeclarations { entries } => {
                    draft = self.part(&draft, C("<declarations>"));
                    for entry in entries {
                        draft = self.part(&draft, C("add entry"));
                        draft = self.part(&draft, N(&entry.name));
                        draft = if let Some(payload) = &entry.payload {
                            self.expression(draft, payload, &[])
                        } else {
                            self.part(&draft, C("without payload"))
                        };
                    }
                    return self.part(&draft, C("finish"));
                }
                Node::TRecord { fields } => {
                    draft = self.part(&draft, C("<record type>"));
                    for (name, ty) in fields {
                        draft = self.part(&draft, C("add field"));
                        draft = self.part(&draft, N(name));
                        draft = self.expression(draft, ty, &[]);
                    }
                    return self.part(&draft, C("finish type"));
                }
                Node::TBind { ty } => {
                    draft = self.part(&draft, C("<bind type>"));
                    return self.expression(draft, ty, &[]);
                }
                Node::TSymbol { .. } | Node::TUnion { .. } => {
                    let members = if let Node::TUnion { members } = node {
                        members.clone()
                    } else {
                        vec![value.clone()]
                    };
                    draft = self.part(&draft, C("<symbol type>"));
                    for (index, member) in members.iter().enumerate() {
                        if index != 0 {
                            draft = self.part(&draft, C("add symbol"));
                        }
                        let Some(Node::TSymbol { name }) = member.as_node() else {
                            panic!("non-symbol union {member:?}")
                        };
                        draft = self.part(&draft, N(name));
                    }
                    return self.part(&draft, C("finish type"));
                }
                Node::TOptional { ty } => {
                    draft = self.part(&draft, C("<optional type>"));
                    return self.expression(draft, ty, &[]);
                }
                Node::TBuiltin { name, args } if args.len() == 1 => {
                    let label = format!("<{name} type>");
                    draft = self.part(&draft, C(&label));
                    return self.expression(draft, &args[0], &[]);
                }
                Node::Var { .. }
                | Node::SelfRef
                | Node::Parent
                | Node::Event
                | Node::Thing { .. }
                | Node::ThingId { .. }
                | Node::Member { .. }
                | Node::StateOf { .. }
                | Node::Variable { .. } => {
                    draft = self.pick(&draft, &Pick::Form(ValueForm::Read));
                    return self.read_expression(draft, &value);
                }
                _ => panic!("typed self-build does not yet implement {node:?}"),
            }
        }
        match value {
            Value::List(items) => self.list_expression(draft, &items),
            Value::Record(fields) => self.record_expression(
                draft,
                &fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect::<Vec<_>>(),
            ),
            Value::Text(text) => self.part(&draft, T(&text)),
            Value::Symbol(name) => {
                draft = self.part(&draft, C("<symbol>"));
                self.part(&draft, N(&name))
            }
            Value::Number(_)
            | Value::Length { .. }
            | Value::Duration(_)
            | Value::Angle(_)
            | Value::Color(_)
            | Value::Flex(_)
            | Value::Path(_) => {
                let choices = self.offered(&Query::ValuePart(draft.clone()));
                let kinds: &[InputKind] = match value {
                    Value::Color(_) => &[InputKind::Color],
                    Value::Number(_) => &[InputKind::Number, InputKind::Length],
                    Value::Length { .. } => &[InputKind::Length],
                    Value::Duration(_) => &[InputKind::Duration],
                    Value::Angle(_) => &[InputKind::Angle],
                    Value::Flex(_) => &[InputKind::Fraction],
                    Value::Path(_) => &[InputKind::Path],
                    _ => unreachable!(),
                };
                let input = choices
                    .iter()
                    .find_map(|choice| match &choice.pick {
                        Pick::Input(input) if kinds.contains(&input.kind) => Some(input.clone()),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("no literal input for {value:?}: {choices:?}"));
                let text = format_value("", &value, true).unwrap();
                self.literals += 1;
                self.editor.complete_value_input(&draft, &input, &text).unwrap()
            }
            _ => panic!("typed self-build has no literal choice for {value:?}: {choices:?}"),
        }
    }

    fn list_expression(&mut self, mut draft: ValueDraft, items: &[Value]) -> ValueDraft {
        draft = self.part(&draft, C("<list>"));
        for item in items {
            draft = self.part(&draft, C("add item"));
            draft = self.expression(draft, item, &[]);
        }
        self.part(&draft, C("finish"))
    }

    fn record_expression(&mut self, mut draft: ValueDraft, entries: &[(Rc<str>, Value)]) -> ValueDraft {
        draft = self.part(&draft, C("<record>"));
        for (name, value) in entries {
            let choices = self.offered(&Query::ValuePart(draft.clone()));
            if choices.iter().any(|c| c.pick == Pick::Field(name.to_string())) {
                draft = self.pick(&draft, &Pick::Field(name.to_string()));
            } else {
                draft = self.part(&draft, C("add field"));
                let choices = self.offered(&Query::ValuePart(draft.clone()));
                if choices.iter().any(|c| c.pick == Pick::Name(name.to_string())) {
                    draft = self.pick(&draft, &Pick::Name(name.to_string()));
                } else {
                    let input = choices
                        .iter()
                        .find_map(|choice| match &choice.pick {
                            Pick::Input(input) if matches!(input.kind, InputKind::Name | InputKind::Text) => {
                                Some(input.clone())
                            }
                            _ => None,
                        })
                        .unwrap();
                    self.names += 1;
                    draft = self.editor.complete_value_input(&draft, &input, name).unwrap();
                }
            }
            draft = self.expression(draft, value, &[]);
        }
        self.part(&draft, C("finish"))
    }

    fn read_expression(&mut self, mut draft: ValueDraft, value: &Value) -> ValueDraft {
        fn prefixes(value: &Value, out: &mut Vec<Value>) {
            if let Some(Node::Member { target, .. } | Node::StateOf { target, .. }) = value.as_node() {
                prefixes(target, out);
            }
            out.push(value.clone());
        }
        let mut chain = Vec::new();
        prefixes(value, &mut chain);
        let initial = draft.clone();
        let dynamic = if let Some(Node::ThingId { id }) = chain[0].as_node() {
            draft = self.part(&draft, C("<thing id>"));
            draft = self.expression(draft, id, &[]);
            true
        } else if !matches!(
            chain[0].as_node(),
            Some(Node::Var { .. } | Node::SelfRef | Node::Parent | Node::Event | Node::Thing { .. })
        ) {
            draft = self.part(&draft, C("<expression receiver>"));
            draft = self.expression(draft, &chain[0], &[]);
            true
        } else {
            false
        };
        let last = chain.len() - 1;
        for (index, path) in chain.into_iter().enumerate() {
            if dynamic && index == 0 && index != last {
                continue;
            }
            let choices = self.offered(&Query::ValuePart(draft.clone()));
            // A receiver's lambda keeps the editor's own parameter names.
            let same = |other: &Value| alpha(other) == alpha(&path);
            let whole = choices.iter().find(|c| matches!(&c.pick, Pick::Value(v) if same(v)));
            let step = choices.iter().find(|c| matches!(&c.pick, Pick::Read(v) if same(v)));
            if let (true, Some(choice)) = (index == last, whole) {
                draft = self.pick(&draft, &choice.pick.clone());
            } else if let Some(choice) = step {
                draft = self.pick(&draft, &choice.pick.clone());
            } else if let Some(Node::Member { name, .. }) = path.as_node() {
                if index != last {
                    let Some(Node::Member { target, name }) = value.as_node() else {
                        panic!("open path needs a final member: {value:?}")
                    };
                    draft = self.part(&initial, C("<expression receiver>"));
                    draft = self.expression(draft, target, &[]);
                    return self.read_member_name(draft, name);
                }
                draft = self.read_member_name(draft, name);
            } else {
                panic!("read path is not offered: {path:?}: {choices:?}");
            }
        }
        draft
    }

    fn read_member_name(&mut self, draft: ValueDraft, name: &str) -> ValueDraft {
        let before = format_package(self.editor.document());
        let choices = self.offered(&Query::ValuePart(draft.clone()));
        let input = choices
            .iter()
            .find_map(|choice| match &choice.pick {
                Pick::Input(input) if input.kind == InputKind::Name => Some(input),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no member name input for {name}: {choices:?}"));
        self.names += 1;
        let next = self.editor.complete_value_input(&draft, input, name).unwrap();
        assert_eq!(format_package(self.editor.document()), before);
        next
    }
}

impl Session {
    fn key_pick(&mut self, draft: &KeyDraft, pick: &Pick) -> KeyDraft {
        let before = format_package(self.editor.document());
        let choices = self.offered(&Query::KeyPart(draft.clone()));
        assert!(choices.iter().any(|c| &c.pick == pick), "{pick:?} not offered: {choices:?}");
        let result = self.editor.choose_key(draft, pick).unwrap();
        assert_eq!(format_package(self.editor.document()), before);
        result
    }

    fn key_expression(&mut self, mut draft: KeyDraft, value: &Value) -> KeyDraft {
        let choices = self.offered(&Query::KeyPart(draft.clone()));
        if choices.iter().any(|c| c.pick == Pick::Value(value.clone())) {
            return self.key_pick(&draft, &Pick::Value(value.clone()));
        }
        if let Some(node) = value.as_node() {
            match node {
                Node::Binary { operator, left, right } => {
                    draft = self.key_pick(&draft, &Pick::Form(ValueForm::Binary(*operator)));
                    draft = self.key_expression(draft, left);
                    return self.key_expression(draft, right);
                }
                Node::Var { .. } | Node::Member { .. } => {
                    draft = self.key_pick(&draft, &Pick::Form(ValueForm::Read));
                    let mut chain = Vec::new();
                    fn collect(value: &Value, chain: &mut Vec<Value>) {
                        if let Some(Node::Member { target, .. }) = value.as_node() {
                            collect(target, chain);
                        }
                        chain.push(value.clone());
                    }
                    collect(value, &mut chain);
                    let last = chain.len() - 1;
                    for (i, value) in chain.into_iter().enumerate() {
                        draft = self.key_pick(
                            &draft,
                            &if i == last { Pick::Value(value) } else { Pick::Read(value) },
                        );
                    }
                    return draft;
                }
                _ => panic!("unsupported self-build key expression {node:?}"),
            }
        }
        let text = match value {
            Value::Text(text) => text.to_string(),
            _ => format_value("", value, true).unwrap(),
        };
        let input = choices
            .iter()
            .find_map(|c| match &c.pick {
                Pick::Input(input)
                    if match value {
                        Value::Text(_) => input.kind == InputKind::Text,
                        Value::Number(_) => input.kind == InputKind::Number,
                        _ => false,
                    } =>
                {
                    Some(input.clone())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no key input for {value:?}: {choices:?}"));
        self.literals += 1;
        self.editor.complete_key_input(&draft, &input, &text).unwrap()
    }

    fn keyed_line(&mut self, path: &str, form: &str, part: &str) -> LineRef {
        self.command("set");
        let mut level = None;
        loop {
            let choices = self.offered(&Query::SetTarget(level.clone()));
            if choices.iter().any(|c| c.pick == Pick::Handler(path.to_string())) {
                break;
            }
            level = Some(
                choices
                    .iter()
                    .find_map(|c| match &c.pick {
                        Pick::Level(Level::Path(prefix)) if path.starts_with(&format!("{prefix}.")) => {
                            Some(Level::Path(prefix.clone()))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("handler {path}: {choices:?}")),
            );
        }
        let target = self.editor.selection().unwrap().clone();
        let mut draft = self.editor.begin_key(&target, path).unwrap();
        let mut arguments = None;
        if form.starts_with('.') {
            let name = part.strip_prefix('.').unwrap();
            draft = self.key_pick(&draft, &Pick::Name(name.to_string()));
        } else {
            let source = part.strip_prefix('(').unwrap().strip_suffix(')').unwrap();
            let Value::List(items) = parse_value("", &format!("[{source}]")).unwrap() else {
                // Reactive filters parse as an expression list.
                let parsed = parse_value("", &format!("[{source}]")).unwrap();
                let Some(Node::List { items }) = parsed.as_node() else { panic!("key arguments {part}") };
                arguments = Some(items.clone());
                return self.finish_key_arguments(draft, path, arguments.unwrap());
            };
            arguments = Some(items.to_vec());
        }
        if let Some(arguments) = arguments {
            return self.finish_key_arguments(draft, path, arguments);
        }
        self.editor.finish_key(&draft).unwrap()
    }

    fn finish_key_arguments(
        &mut self,
        mut draft: KeyDraft,
        path: &str,
        mut arguments: Vec<Value>,
    ) -> LineRef {
        if path == "logic.when" {
            let changes = arguments.last() == Some(&Value::symbol("changes"));
            if changes {
                arguments.pop();
            }
            draft = self.key_pick(&draft, &Pick::Name(if changes { "changes" } else { "condition" }.into()));
        }
        for value in arguments {
            draft = self.key_expression(draft, &value);
        }
        if !draft.is_complete() {
            draft = self.key_pick(&draft, &Pick::Finish);
        }
        self.editor.finish_key(&draft).unwrap()
    }

    fn value_line(&mut self, key: &str) -> LineRef {
        self.command("set");
        let mut level = None;
        loop {
            let choices = self.offered(&Query::SetTarget(level.clone()));
            if let Some(line) = choices.iter().find_map(|c| match &c.pick {
                Pick::Line(line) if line.key == key => Some(line.clone()),
                _ => None,
            }) {
                return line;
            }
            level = Some(
                choices
                    .iter()
                    .find_map(|c| match &c.pick {
                        // A group that has its own line lists it first inside its level.
                        Pick::Level(Level::Path(prefix))
                            if key == prefix || key.starts_with(&format!("{prefix}.")) =>
                        {
                            Some(Level::Path(prefix.clone()))
                        }
                        Pick::Level(Level::Arguments) if !key.contains('.') => Some(Level::Arguments),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("line {key}: {choices:?}")),
            );
        }
    }
}

/// Applies an act's command without the typed choices, to reach a later act
/// quickly (`DESEN_REPLAY_FROM`).
fn apply_directly(
    session: &mut Session,
    pending: &mut BTreeMap<(ThingRef, String), LineRef>,
    act: &script::Act,
) {
    let page = |session: &Session| session.editor.page().unwrap().clone();
    let selected = |session: &Session| session.editor.selection().unwrap().clone();
    let command = match act {
        script::Act::NewProject { identity } => {
            let source = format!("desen 1\n\npackage {identity}\n  version: \"0.0.0\"\n  engine: \"1.0\"\n");
            let (package, _) = parse_package(&[
                ("package.dsn".into(), source.into_bytes()),
                ("pages/page-1.dsn".into(), b"page page-1\n".to_vec()),
            ]);
            *session = super::editor_replay::session(&package.unwrap());
            return;
        }
        script::Act::Create { kind } => {
            let kind = if kind == "page" { CreateKind::Page } else { CreateKind::Template };
            let choices = session.offered(&Query::CreateName(kind));
            let Some(Pick::Name(name)) =
                choices.iter().map(|c| c.pick.clone()).find(|p| matches!(p, Pick::Name(_)))
            else {
                panic!("no engine name for {kind:?}")
            };
            Command::Create(kind, name)
        }
        script::Act::PageName { text } => Command::Rename(Target::Page(page(session)), text.to_string()),
        script::Act::AddRoot => Command::Add(Placement::Area(page(session))),
        script::Act::Open { file } => {
            let page = match (file.strip_prefix("pages/"), file.strip_prefix("templates/")) {
                (Some(name), _) => Page::new(name.trim_end_matches(".dsn")),
                (_, Some(name)) => Page::template(name.trim_end_matches(".dsn")),
                _ => panic!("unknown file {file}"),
            };
            Command::Open(page)
        }
        script::Act::Select { thing } => Command::Select(Some(ThingRef::from_identity(thing).unwrap())),
        script::Act::Add { inside } => {
            Command::Add(Placement::Inside(ThingRef::from_identity(inside).unwrap()))
        }
        script::Act::Name { text } => Command::Rename(Target::Thing(selected(session)), text.to_string()),
        script::Act::Set { key, text } => {
            let target = selected(session);
            let line =
                pending.remove(&(target.clone(), key.clone())).unwrap_or_else(|| LineRef::new(&target, key));
            Command::Set(line, parse_value(key, text).unwrap())
        }
        script::Act::Key { path, form, part } if form.starts_with('.') => {
            let line = LineRef::new(&selected(session), &format!("{path}{part}"));
            pending.insert((line.thing.clone(), line.key.clone()), line);
            return;
        }
        script::Act::Key { path, form, part } => {
            let line = session.keyed_line(path, form, part);
            pending.insert((line.thing.clone(), line.key.clone()), line);
            return;
        }
        script::Act::Entry { text } => Command::SetEntry(Some(text.to_string())),
        script::Act::Place { x, y } => Command::Place(
            selected(session),
            crate::syntax::document::CanvasPlacement { x: x.parse().unwrap(), y: y.parse().unwrap() },
        ),
    };
    session.run(command);
}

/// The editor writes no `state.local` type that equals the type of its
/// default's literal (08 §8.10 item 3), so a design that spells one out is
/// compared without it.
fn without_default_types(value: &Value) -> Value {
    let Some(Node::Declarations { entries }) = value.as_node() else { return value.clone() };
    let entries = entries
        .iter()
        .map(|entry| {
            let redundant = match (&entry.ty, &entry.value) {
                (Some(ty), Some(default)) => {
                    crate::types::lower::lower_param(ty, crate::types::lower::NameContext::Package)
                        .ok()
                        .map(|parameter| parameter.ty)
                        == crate::check::scalar_literal_type(default)
                }
                _ => false,
            };
            DeclEntry { ty: if redundant { None } else { entry.ty.clone() }, ..entry.clone() }
        })
        .collect();
    expr(Node::Declarations { entries })
}

fn alpha(value: &Value) -> Value {
    scoped(value, &[], &mut Some(0))
}

fn alpha_package(package: &Package) -> Package {
    // Normalize real, printable source before assigning AST-only binding IDs.
    let files = format_package(package);
    assert!(!files.is_empty(), "the package must be printable before alpha comparison");
    let files = files.into_iter().map(|(path, source)| (path, source.into_bytes())).collect::<Vec<_>>();
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let mut package = package.unwrap();
    notes::strip_notes(&mut package);
    fn tree(tree: &mut ThingTree) {
        for thing in &mut tree.things {
            for (key, member) in thing
                .properties
                .iter_mut()
                .map(|(key, member)| (key.as_str(), member))
                .chain(thing.arguments.iter_mut().map(|(key, member)| (key.as_str(), member)))
            {
                member.value = alpha(&member.value);
                if key == "state.local" {
                    member.value = without_default_types(&member.value);
                }
            }
        }
    }
    for page in package.pages.values_mut() {
        for root in &mut page.trees {
            tree(root);
        }
    }
    for root in package.templates.values_mut() {
        tree(root);
    }
    package
}

fn ordered_alpha_package(package: &Package) -> String {
    // Debug prints the canonical AST and ordered record entries without
    // requiring the AST-only lambda binding IDs to be valid source names.
    format!("{:?}", alpha_package(package))
}

fn playground_runs_and_paints(package: &Package) {
    use crate::base::archive::{Archive, Entry};
    use crate::engine::{Engine, Reply};
    use desen_frame::{
        Input, InputKind, Launch, Load, Message, MessageBody, Modifiers, Point, PointerButton, PointerInput,
        PointerPhase, PointerType, TickOutput,
    };
    let archive = Archive::from_entries(
        format_package(package)
            .into_iter()
            .map(|(path, text)| Entry { path, bytes: text.into_bytes() })
            .collect(),
    )
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine
        .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!()
    };
    assert!(loaded.ok, "{:?}", loaded.diagnostics);
    engine.send(Message {
        t: 1.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: test_host::environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let mut renderer = desen_render_cpu::Renderer::new();
    let mut pixels = Vec::new();
    let mut time = 1.0;
    let mut input = 0;
    fn tick(
        engine: &mut Engine,
        renderer: &mut desen_render_cpu::Renderer,
        pixels: &mut Vec<u8>,
        time: &mut f64,
    ) -> TickOutput {
        *time += 1.0;
        let Reply::Tick(out) = engine.send(Message { t: *time, body: MessageBody::Tick }) else { panic!() };
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        if let Some(frame) = &out.frame {
            pixels.resize(frame.size.width as usize * frame.size.height as usize * 4, 0);
            let report = renderer.render(frame, pixels).unwrap();
            assert!(report.skipped.is_empty(), "{report:?}");
        }
        *out
    }
    tick(&mut engine, &mut renderer, &mut pixels, &mut time);
    assert!(renderer.glyph_count() > 0);
    const ROOT: &str = "screens/playground.dsn#playground";
    assert_eq!(engine.state(ROOT, "tool"), Some(Value::symbol("select")));
    let document = engine.state(ROOT, "document").unwrap();
    assert_ne!(document, Value::None, "the generated editor actually opens its own package");
    for (tool, expected) in [("add", "add"), ("select", "select")] {
        let before = pixels.clone();
        let identity = format!("{ROOT}/stage/toolbar/{tool}");
        let bounds = engine.bounds(engine.find(&identity).unwrap()).unwrap();
        assert!(bounds.width > 0.0 && bounds.height > 0.0);
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            input += 1;
            time += 1.0;
            engine.send(Message {
                t: time,
                body: MessageBody::Input(Input {
                    id: input,
                    kind: InputKind::Pointer(PointerInput {
                        kind: phase,
                        pointer: 1,
                        pointer_type: PointerType::Mouse,
                        button: Some(PointerButton::Primary),
                        buttons: if phase == PointerPhase::Down {
                            vec![PointerButton::Primary]
                        } else {
                            Vec::new()
                        },
                        position: Point {
                            x: (bounds.x + bounds.width / 2.0) as f32,
                            y: (bounds.y + bounds.height / 2.0) as f32,
                        },
                        pressure: if phase == PointerPhase::Down { 1.0 } else { 0.0 },
                        modifiers: Modifiers::default(),
                    }),
                }),
            });
            tick(&mut engine, &mut renderer, &mut pixels, &mut time);
        }
        assert_eq!(engine.state(ROOT, "tool"), Some(Value::symbol(expected)));
        assert!(pixels != before, "pointer selection changes real authored button pixels");
        assert_eq!(
            engine.state(ROOT, "document"),
            Some(document.clone()),
            "tool selection edits no document"
        );
    }
}

fn assert_alpha_comparison_preserves_binding_and_source_structure() {
    let a = |s: &str| format!("{:?}", alpha(&parse_value("state.derived", s).unwrap()));
    assert_ne!(a("{a:1,b:2}"), a("{b:2,a:1}"));
    assert_ne!(a("[{a:1,b:2}]"), a("[{b:2,a:1}]"));
    assert_eq!(a("{a: map([1], $x -> $x)}"), a("{a: map([1], $y -> $y)}"));
    assert_eq!(a("map([1], $a -> $a + $free)"), a("map([1], $b -> $b + $free)"));
    for wrong in [
        "map([1], $a -> $a + $other)",
        "map([2], $a -> $a + $free)",
        "map([1], ($a, $i) -> $i + $free)",
        "map([1], $a -> map([2], $b -> $a + $free))",
    ] {
        assert_ne!(a("map([1], $a -> $a + $free)"), a(wrong), "{wrong}");
    }
    assert_ne!(a("map([1], ($a, $i) -> $a - $i)"), a("map([1], ($a, $i) -> $i - $a)"));
    assert_ne!(a("map([1], $a -> map([2], $b -> $a + $b))"), a("map([1], $a -> map([2], $b -> $b + $b))"));
    assert_eq!(a("map([1], $a -> map([2], $b -> $a + $b))"), a("map([1], $x -> map([2], $y -> $x + $y))"));
    let source = parse_value("state.derived", "map([1], $a -> map([2], $a -> $a))").unwrap();
    assert_eq!(renamed(&source, &[("a".into(), "outer".into())]), source);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen");
    let archive = crate::base::archive::archive_folder(&root).unwrap();
    let files =
        archive.entries().iter().map(|entry| (entry.path.clone(), entry.bytes.clone())).collect::<Vec<_>>();
    let (original, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let original = original.unwrap();
    let mut wrong = original.clone();
    wrong.manifest.owner = "wrong-owner".into();
    assert_ne!(ordered_alpha_package(&original), ordered_alpha_package(&wrong));
    let mut wrong = original.clone();
    wrong.pages.values_mut().next().unwrap().trees[0].things[0].name = "wrong-root".into();
    assert_ne!(ordered_alpha_package(&original), ordered_alpha_package(&wrong));
}

#[test]
#[ignore = "Run by scripts/check.sh in release"]
fn the_existing_playground_plan_is_replayed_with_typed_choices() {
    assert_alpha_comparison_preserves_binding_and_source_structure();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen");
    let archive = crate::base::archive::archive_folder(&root).unwrap();
    let files = archive
        .entries()
        .iter()
        .map(|entry| {
            (
                entry.path.clone(),
                crate::syntax::document::Content::from_bytes(&entry.path, entry.bytes.clone()),
            )
        })
        .collect();
    let answer = script::AnswerKey::new(files);
    let plan = script::generate(&answer).unwrap();
    assert_eq!(plan.len(), 908, "the original MVP 1 plan remains complete");
    let expected_valid = plan.iter().filter(|step| step.mistake.is_none()).count();
    assert_eq!(expected_valid, 905, "every original valid act remains in the plan");
    let expected_refused = plan.len() - expected_valid;
    assert_eq!(expected_refused, 3, "the original MVP 1 rejected-input checks stay in the plan");
    let mut session = session(answer.package());
    let mut pending: BTreeMap<(ThingRef, String), LineRef> = BTreeMap::new();
    let mut valid = 0;
    let mut refused = 0;
    let resume_typed_from: usize =
        std::env::var("DESEN_REPLAY_FROM").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    for (i, step) in plan.iter().enumerate() {
        println!("typed playground {}/{}: {}", i + 1, plan.len(), step.act.describe());
        if i + 1 < resume_typed_from {
            if step.mistake.is_some() {
                refused += 1;
            } else {
                apply_directly(&mut session, &mut pending, &step.act);
                valid += 1;
            }
            continue;
        }
        if step.mistake.is_some() {
            // The old raw-DSL parse/type/unknown controls remain covered by
            // the unchanged MVP 1 tests. This path rejects typed input instead.
            let script::Act::Set { key, .. } = &step.act else { panic!() };
            let line = session.value_line(key);
            let draft = session.editor.begin_value(&line).unwrap();
            let before = format_package(session.editor.document());
            let choices = session.offered(&Query::ValuePart(draft.clone()));
            match step.mistake.unwrap() {
                script::Mistake::Parse => {
                    let input = choices.iter().find_map(|c| match &c.pick {
                        Pick::Input(input)
                            if input.kind != InputKind::Text && input.kind != InputKind::Name =>
                        {
                            Some(input)
                        }
                        _ => None,
                    });
                    match input {
                        Some(input) => {
                            assert!(session.editor.complete_value_input(&draft, input, "[").is_err());
                        }
                        // A line of fixed choices takes no typed text: the mistake cannot be made.
                        None => assert!(
                            !choices.iter().any(|c| matches!(c.pick, Pick::Input(_))),
                            "an unparsable literal needs a literal input: {choices:?}"
                        ),
                    }
                }
                script::Mistake::Type => assert!(
                    session
                        .editor
                        .choose_value(&draft, &Pick::Value(Value::record(Default::default())))
                        .is_err()
                ),
                script::Mistake::Unknown => assert!(
                    session
                        .editor
                        .choose_value(&draft, &Pick::Value(expr(Node::Var { name: "missing-name".into() })))
                        .is_err()
                ),
            }
            assert_eq!(format_package(session.editor.document()), before);
            refused += 1;
            continue;
        }
        match &step.act {
            script::Act::NewProject { identity } => {
                let source =
                    format!("desen 1\n\npackage {identity}\n  version: \"0.0.0\"\n  engine: \"1.0\"\n");
                let (package, diagnostics) = parse_package(&[
                    ("package.dsn".into(), source.into_bytes()),
                    ("pages/page-1.dsn".into(), b"page page-1\n".to_vec()),
                ]);
                assert!(diagnostics.is_empty());
                session = super::editor_replay::session(&package.unwrap());
                session.names += 1;
            }
            script::Act::Create { kind } => {
                let kind = if kind == "page" { CreateKind::Page } else { CreateKind::Template };
                session.command("create");
                assert_eq!(session.choose(&Query::CreateKind, kind.label()), Pick::Kind(kind));
                let choices = session.offered(&Query::CreateName(kind));
                let Pick::Name(name) =
                    &choices.iter().find(|c| matches!(c.pick, Pick::Name(_))).unwrap().pick
                else {
                    panic!()
                };
                session.run(Command::Create(kind, name.clone()));
            }
            script::Act::PageName { text } => {
                session.command("rename");
                let target = Target::Page(session.editor.page().unwrap().clone());
                assert_eq!(
                    session.choose(&Query::RenameTarget, &target.identity()),
                    Pick::Target(target.clone())
                );
                session.input(&Query::RenameName(target), "<name>", text);
            }
            script::Act::AddRoot => {
                session.command("add");
                let placement = Placement::Area(session.editor.page().unwrap().clone());
                assert_eq!(
                    session.choose(&Query::AddPlacement, &placement.label()),
                    Pick::Placement(placement.clone())
                );
                session.run(Command::Add(placement));
            }
            script::Act::Open { file } => {
                session.command("open");
                let Pick::Page(page) = session.choose(&Query::OpenPage, file) else { panic!() };
                session.run(Command::Open(page));
            }
            script::Act::Select { thing } => session.select(&ThingRef::from_identity(thing).unwrap()),
            script::Act::Add { inside } => {
                session.command("add");
                let placement = Placement::Inside(ThingRef::from_identity(inside).unwrap());
                assert_eq!(
                    session.choose(&Query::AddPlacement, &placement.label()),
                    Pick::Placement(placement.clone())
                );
                session.run(Command::Add(placement));
            }
            script::Act::Name { text } => {
                session.command("rename");
                let target = Target::Thing(session.editor.selection().unwrap().clone());
                assert_eq!(
                    session.choose(&Query::RenameTarget, &target.identity()),
                    Pick::Target(target.clone())
                );
                session.input(&Query::RenameName(target), "<name>", text);
            }
            script::Act::Set { key, text } => {
                let target = session.editor.selection().unwrap().clone();
                let line = pending.remove(&(target, key.clone())).unwrap_or_else(|| session.value_line(key));
                let value = parse_value(key, text).unwrap();
                let draft = session.editor.begin_value(&line).unwrap();
                let draft = session.expression(draft, &value, &[]);
                assert!(draft.is_complete(), "{line:?}: {draft:?}");
                session.run(session.editor.finish_value(&draft).unwrap());
            }
            script::Act::Key { path, form, part } => {
                let line = session.keyed_line(path, form, part);
                pending.insert((line.thing.clone(), line.key.clone()), line);
            }
            script::Act::Entry { text } => {
                session.command("set-entry");
                let Pick::Entry(target) = session.choose(&Query::SetEntryTarget, text) else { panic!() };
                session.run(Command::SetEntry(target));
            }
            script::Act::Place { x, y } => {
                session.command("place");
                let target = session.editor.selection().unwrap().clone();
                assert_eq!(
                    session.choose(&Query::PlaceTarget, &target.identity()),
                    Pick::Target(Target::Thing(target.clone()))
                );
                session.input(&Query::PlaceX(target.clone()), "<number>", x);
                session.input(&Query::PlaceY(target), "<number>", y);
            }
        }
        valid += 1;
    }
    assert_eq!((valid, refused), (expected_valid, expected_refused));
    assert!(pending.is_empty());
    assert!(session.editor.errors().is_empty(), "{:?}", session.editor.errors());
    let expected = Editor::new(answer.package());
    assert_eq!(ordered_alpha_package(session.editor.document()), ordered_alpha_package(expected.document()));
    playground_runs_and_paints(session.editor.document());
    session.report(&format!("Playground typed replay ({valid} valid acts, {refused} typed refusals)"));
}

#[test]
fn first_derived_list_uses_the_real_nested_lambda_choices() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen");
    let archive = crate::base::archive::archive_folder(&root).unwrap();
    let files =
        archive.entries().iter().map(|entry| (entry.path.clone(), entry.bytes.clone())).collect::<Vec<_>>();
    let (package, diagnostics) = parse_package(&files);
    assert!(diagnostics.is_empty());
    let package = package.unwrap();
    let original = package.pages["playground"].trees[0].root().unwrap();
    let local = original.property("state.local").unwrap();
    let source = format!(
        "page playground\n\nthing playground\n  state.local: {}\n",
        format_value("state.local", &local.value, true).unwrap()
    );
    let (seed, diagnostics) = parse_package(&[
        (
            "package.dsn".into(),
            b"desen 1\n\npackage desen/playground\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        ("pages/playground.dsn".into(), source.into_bytes()),
    ]);
    assert!(diagnostics.is_empty());
    let mut session = session(&seed.unwrap());
    assert!(session.editor.errors().is_empty(), "{:?}", session.editor.errors());
    session.select(&ThingRef::from_identity("pages/playground.dsn#playground").unwrap());
    let Node::Declarations { entries } = original.property("state.derived").unwrap().value.as_node().unwrap()
    else {
        panic!()
    };
    let line = session.value_line("state.derived");
    let draft = session.editor.begin_value(&line).unwrap();
    let value = expr(Node::Declarations { entries: vec![entries[0].clone()] });
    let checked = session.editor.apply(&Command::Set(line, value.clone())).unwrap();
    assert!(checked.errors().is_empty(), "the original typed initializer is valid");
    let draft = session.expression(draft, &value, &[]);
    assert!(draft.is_complete());
    session.run(session.editor.finish_value(&draft).unwrap());
}
