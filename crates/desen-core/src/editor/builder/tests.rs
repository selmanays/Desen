//! Completion rejects incompatible shapes before enumerating their contents.

#![allow(clippy::unwrap_used, clippy::panic)]

use super::*;
use crate::editor::{Page, ThingRef};

fn fixture() -> (Editor, ValueDraft, Hole) {
    let files = [
        (
            "package.dsn".into(),
            b"desen 1\n\npackage acme/shapes\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        ("pages/work.dsn".into(), b"page work\n\nthing root\n".to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    let line =
        LineRef::new(&ThingRef { page: Page::new("work"), path: vec!["root".into()] }, "existence.opacity");
    let draft = editor.begin_value(&line).unwrap();
    let Part::Hole(context) = &draft.state.root else { panic!() };
    let context = context.clone();
    (editor, draft, context)
}

fn numeric_lambda(body: Value) -> Value {
    expr(Node::Call {
        function: "sum".into(),
        args: vec![
            Value::list(vec![Value::Number(1.0)]),
            expr(Node::Lambda { params: vec!["element".into()], body }),
        ],
    })
}

#[test]
fn result_probe_distinguishes_missing_arguments_from_incompatible_complete_calls() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let line = draft.line();
        let fits = |ty: &Type, build: fn(Value) -> Value| {
            crate::check::editor_result_fits(
                types,
                &line.thing.identity(),
                &line.key,
                &EditorScope::default(),
                ty,
                build,
            )
        };
        assert!(!fits(&Type::record([("amount".into(), Type::Number)]), numeric_lambda));
        assert!(fits(&Type::Number, numeric_lambda));
        assert!(fits(&Type::Number, |value| expr(Node::Call { function: "min".into(), args: vec![value] })));
    });
}

fn no_shape_search(expected_visits: usize, make: impl FnOnce(&Hole) -> Part) {
    let (editor, mut draft, context) = fixture();
    let shape = make(&context);
    Rc::make_mut(&mut draft.state).root = Part::Call {
        target: Callable::Function("sum".into()),
        arguments: vec![
            Part::Value(Value::list(vec![Value::Number(1.0)])),
            Part::Lambda {
                parameters: vec![("element".into(), Type::Number)],
                body: Box::new(shape.clone()),
            },
        ],
        closed: false,
        context,
    };
    crate::check::with_editor_context(editor.document(), |types| {
        WITNESSES.with(|count| count.set(0));
        let accepted = completions(
            &draft,
            &shape,
            types,
            &active_scope(&draft.state.root, &draft),
            &mut Search::default(),
            &mut |value| {
                let mut root = draft.state.root.clone();
                *root.active_mut().unwrap() = Part::Value(value);
                locally_valid(&editor, &draft, &root.value())
            },
        );
        assert!(!accepted);
        WITNESSES.with(|count| {
            assert_eq!(count.get(), expected_visits, "an incompatible shape must not visit its fields/items")
        });
    });
}

#[test]
fn incompatible_record_shape_does_not_search_field_combinations() {
    no_shape_search(1, |context| Part::Record {
        fields: ["a", "b", "c", "d"]
            .into_iter()
            .map(|name| Field { name: name.into(), ty: Type::Number })
            .collect(),
        context: context.clone(),
        entries: Vec::new(),
        closed: false,
    });
}

#[test]
fn incompatible_list_shape_does_not_search_item_combinations() {
    no_shape_search(1, |context| Part::List {
        item: Hole { ty: Type::Number, ..context.clone() },
        items: Vec::new(),
        closed: false,
    });
}

#[test]
fn implicit_record_shape_keeps_its_surrounding_expression() {
    no_shape_search(2, |context| {
        Part::Hole(Hole {
            ty: Type::record([
                ("a".into(), Type::Number),
                ("b".into(), Type::Number),
                ("c".into(), Type::Number),
                ("d".into(), Type::Number),
            ]),
            whole: false,
            ..context.clone()
        })
    });
    record_literals_keep_contextual_map_typing();
}

fn record_literals_keep_contextual_map_typing() {
    let (editor, mut draft, context) = fixture();
    let shape = Part::Record {
        fields: vec![Field { name: "a".into(), ty: Type::Number }].into(),
        context: Hole { whole: false, ..context.clone() },
        entries: Vec::new(),
        closed: false,
    };
    Rc::make_mut(&mut draft.state).root = Part::Call {
        target: Callable::Function("count".into()),
        arguments: vec![Part::Call {
            target: Callable::Function("keys".into()),
            arguments: vec![shape.clone()],
            closed: false,
            context: context.clone(),
        }],
        closed: false,
        context,
    };
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(completions(
            &draft,
            &shape,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| {
                let mut root = draft.state.root.clone();
                *root.active_mut().unwrap() = Part::Value(value);
                locally_valid(&editor, &draft, &root.value())
            }
        ));
    });
}

#[test]
fn partial_arithmetic_uses_the_real_result_constraints() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let fits = |key: &str, ty: &Type, operator: BinaryOp| {
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                key,
                &EditorScope::default(),
                ty,
                |value| expr(Node::Binary { operator, left: value, right: hole() }),
            )
        };
        assert!(!fits("existence.opacity", &Type::Time, BinaryOp::Add));
        assert!(fits("existence.opacity", &Type::Number, BinaryOp::Add));
        assert!(fits("geometry.size.width", &Type::Number, BinaryOp::Add));
    });
}

#[test]
fn complete_sibling_overloads_do_not_hide_an_incompatible_result() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let fits = |ty: &str, sibling: &str, result: &Type| {
            let declaration = crate::syntax::parse_value(
                "state.local",
                &format!("{{ $first: {ty} = {sibling}, $second: number = ? }}"),
            )
            .unwrap();
            let mut edit = crate::editor::tree::Edit::new(editor.document());
            let line = LineRef::new(&draft.line().thing, "state.local");
            edit.run(&Command::Set(line, declaration.clone())).unwrap();
            let errors = crate::editor::validity::Errors::of(&edit.document);
            assert!(errors.list().iter().all(|error| error.code == "D6203"), "{:?}", errors.list());
            let scope = EditorScope {
                document: Some(Rc::new(edit.document)),
                declaration: Some(crate::check::EditorDeclaration { index: 1 }),
                ..EditorScope::default()
            };
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "state.local",
                &scope,
                result,
                |value| {
                    let Node::Declarations { mut entries } = declaration.as_node().unwrap().clone() else {
                        panic!()
                    };
                    entries[1].value = Some(value);
                    expr(Node::Declarations { entries })
                },
            )
        };
        assert!(
            !fits("time", "now()", &Type::Time),
            "a complete zero-argument overload cannot defer another entry's error"
        );
        assert!(
            !fits("number", "min([1, 2])", &Type::Time),
            "a complete list overload cannot defer another entry's error"
        );
        assert!(fits("time", "now()", &Type::Number));
        assert!(fits("number", "min([1, 2])", &Type::Number));
    });
}

#[test]
fn call_parameters_constrain_partial_argument_expressions() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let fits = |function: &str, result: &Type, key: &str| {
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                key,
                &EditorScope::default(),
                result,
                |value| {
                    let argument = expr(Node::Binary { operator: BinaryOp::Sub, left: value, right: hole() });
                    let args =
                        if function == "starts-with" { vec![argument, hole()] } else { vec![argument] };
                    expr(Node::Call { function: function.into(), args })
                },
            )
        };
        assert!(!fits("starts-with", &Type::Time, "existence.visible"));
        assert!(!fits("starts-with", &Type::Number, "existence.visible"));
        assert!(fits("round", &Type::Number, "existence.opacity"));
        assert!(fits("round", &Type::Length, "geometry.size.width"));
    });
}

#[test]
fn incompatible_arguments_cannot_be_repaired_by_adding_call_arguments() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let fits = |ty: &Type, partial: bool| {
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "existence.opacity",
                &EditorScope::default(),
                ty,
                |value| {
                    let operand = if partial {
                        expr(Node::Binary { operator: BinaryOp::Sub, left: value, right: hole() })
                    } else {
                        value
                    };
                    expr(Node::Call {
                        function: "sum".into(),
                        args: vec![expr(Node::Unary { operator: UnaryOp::Minus, operand })],
                    })
                },
            )
        };
        assert!(!fits(&Type::Text, false), "a concrete unary type error cannot be repaired by a selector");
        assert!(!fits(&Type::Text, true), "an impossible partial argument cannot be repaired by a selector");
        assert!(!fits(&Type::Number, false));
        assert!(fits(&Type::Any, false), "an actual any argument remains permitted");
        let fits = |ty: &Type, lambda: bool| {
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "existence.opacity",
                &EditorScope::default(),
                ty,
                |value| {
                    let argument = if lambda {
                        expr(Node::Lambda { params: vec!["element".into()], body: value })
                    } else {
                        value
                    };
                    expr(Node::Call { function: "sum".into(), args: vec![argument] })
                },
            )
        };
        assert!(!fits(&Type::Number, true), "no longer sum overload takes a lambda first");
        assert!(fits(&Type::list(Type::record([("amount".into(), Type::Number)])), false));
    });
}

#[test]
fn partial_arithmetic_tests_use_the_real_possible_results() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let fits = |ty: &Type, operator: BinaryOp| {
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "existence.opacity",
                &EditorScope::default(),
                ty,
                |left| {
                    expr(Node::Cond {
                        test: expr(Node::Binary { operator, left, right: hole() }),
                        then: Value::Number(0.0),
                        otherwise: Value::Number(1.0),
                    })
                },
            )
        };
        assert!(!fits(&Type::Number, BinaryOp::Add));
        assert!(!fits(&Type::Number, BinaryOp::Sub));
        assert!(!fits(&Type::Number, BinaryOp::Mul));
        assert!(!fits(&Type::Time, BinaryOp::Sub));
        assert!(fits(&Type::Number, BinaryOp::Div), "an any divisor can retain an any result");
        assert!(fits(&Type::list(Type::Number), BinaryOp::Add), "a list with any can retain any");
        assert!(fits(&Type::Any, BinaryOp::Add), "unknown operands are still inconclusive");
    });
    let value = crate::syntax::parse_value("existence.opacity", "(1 + ?) ? 0 : 1").unwrap();
    let mut edit = crate::editor::tree::Edit::new(editor.document());
    edit.run(&Command::Set(draft.line().clone(), value)).unwrap();
    let errors = crate::editor::validity::Errors::of(&edit.document);
    let codes: Vec<_> = errors.list().iter().filter(|d| d.is_error()).map(|d| d.code).collect();
    assert_eq!(codes, ["D6203"], "ordinary source checking retains unresolved-node diagnostics");
}

#[test]
fn partial_arithmetic_equality_uses_the_real_overlap_relation() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let fits = |known: &Type, compared: Value, operator: BinaryOp, reverse: bool| {
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "existence.visible",
                &EditorScope::default(),
                known,
                |value| {
                    let arithmetic = expr(Node::Binary { operator, left: value, right: hole() });
                    let (left, right) = if reverse { (arithmetic, compared) } else { (compared, arithmetic) };
                    expr(Node::Binary { operator: BinaryOp::Ne, left, right })
                },
            )
        };
        for reverse in [false, true] {
            assert!(!fits(&Type::Number, Value::text("text"), BinaryOp::Add, reverse));
            assert!(!fits(&Type::Time, Value::text("text"), BinaryOp::Sub, reverse));
            assert!(fits(&Type::Number, Value::Number(0.0), BinaryOp::Add, reverse));
            assert!(fits(&Type::Number, Value::text("text"), BinaryOp::Div, reverse));
            assert!(fits(&Type::Any, Value::text("text"), BinaryOp::Add, reverse));
            assert!(fits(&Type::list(Type::Number), Value::list(Vec::new()), BinaryOp::Add, reverse));
        }
    });
    let source = crate::syntax::parse_value("existence.visible", "\"text\" != (0 + ?)").unwrap();
    let mut edit = crate::editor::tree::Edit::new(editor.document());
    edit.run(&Command::Set(LineRef::new(&draft.line().thing, "existence.visible"), source)).unwrap();
    let errors = crate::editor::validity::Errors::of(&edit.document);
    assert!(errors.list().iter().any(|error| error.code == "D6203"));
    assert!(errors.list().iter().all(|error| error.code == "D6203"), "{:?}", errors.list());
}

fn partial_context_fits(
    known: &Type,
    operator: BinaryOp,
    key: &str,
    wrap: impl FnOnce(Value) -> Value,
) -> bool {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        crate::check::editor_result_fits(
            types,
            &draft.line().thing.identity(),
            key,
            &EditorScope::default(),
            known,
            |value| wrap(expr(Node::Binary { operator, left: value, right: hole() })),
        )
    })
}

#[test]
fn partial_results_reach_coalesce_through_the_actual_checker() {
    let fits = |known: &Type, operator| {
        partial_context_fits(known, operator, "existence.visible", |left| {
            expr(Node::Binary { operator: BinaryOp::Coalesce, left, right: Value::Boolean(false) })
        })
    };
    assert!(!fits(&Type::Number, BinaryOp::Sub));
    assert!(!fits(&Type::Time, BinaryOp::Sub));
    assert!(fits(&Type::Number, BinaryOp::Div));
    assert!(fits(&Type::Any, BinaryOp::Sub));
    assert!(partial_context_fits(&Type::Number, BinaryOp::Sub, "existence.opacity", |left| {
        expr(Node::Binary { operator: BinaryOp::Coalesce, left, right: Value::Number(0.0) })
    }));
}

#[test]
fn partial_results_reach_membership_through_the_actual_checker() {
    let fits = |known: &Type, operator| {
        partial_context_fits(known, operator, "existence.visible", |right| {
            expr(Node::Binary { operator: BinaryOp::In, left: Value::Number(0.0), right })
        })
    };
    assert!(!fits(&Type::Number, BinaryOp::Sub));
    assert!(!fits(&Type::Time, BinaryOp::Sub));
    assert!(fits(&Type::list(Type::Number), BinaryOp::Add));
    assert!(fits(&Type::Any, BinaryOp::Sub));
}

#[test]
fn partial_results_compose_through_nested_operations_and_calls() {
    let fits = |known: &Type, operator| {
        partial_context_fits(known, operator, "existence.opacity", |left| {
            expr(Node::Call {
                function: "count".into(),
                args: vec![expr(Node::Binary { operator: BinaryOp::Add, left, right: hole() })],
            })
        })
    };
    assert!(!fits(&Type::Number, BinaryOp::Sub));
    assert!(fits(&Type::list(Type::Number), BinaryOp::Add));
    assert!(fits(&Type::Any, BinaryOp::Sub));
    let (editor, draft, _) = fixture();
    for (key, source) in [
        ("existence.opacity", "(0 - ?) ?? 0"),
        ("existence.visible", "0 in (0 - ?)"),
        ("existence.opacity", "count((0 - ?) + ?)"),
    ] {
        let value = crate::syntax::parse_value(key, source).unwrap();
        let mut edit = crate::editor::tree::Edit::new(editor.document());
        edit.run(&Command::Set(LineRef::new(&draft.line().thing, key), value)).unwrap();
        let errors = crate::editor::validity::Errors::of(&edit.document);
        assert!(errors.list().iter().any(|error| error.code == "D6203"));
        assert!(errors.list().iter().all(|error| error.code == "D6203"), "{source}: {:?}", errors.list());
    }
}

#[test]
fn emit_payload_choices_follow_the_record_grammar_before_searching_completions() {
    let files = [
        (
            "package.dsn".into(),
            b"desen 1\n\npackage acme/emit-grammar\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        (
            "pages/work.dsn".into(),
            b"page work\n\nthing root\n  events.custom: [report: { count: number }]\n".to_vec(),
        ),
    ];
    let (package, errors) = crate::check::check_files(&files);
    assert!(!errors.iter().any(|error| error.is_error()), "{errors:?}");
    let editor = Editor::new(&package.unwrap());
    let line = LineRef::new(
        &ThingRef { page: Page::new("work"), path: vec!["root".into()] },
        "interaction.pointer.click",
    );
    let mut draft = editor.begin_value(&line).unwrap();
    crate::check::with_editor_context(editor.document(), |types| {
        for pick in [Pick::Form(ValueForm::Emit), Pick::Name("report".into()), Pick::Field("payload".into())]
        {
            let prior = draft.clone();
            apply_pick(&mut Rc::make_mut(&mut draft.state).root, &pick, types, &prior).unwrap();
        }
        let offered = choices(&draft, types);
        assert!(offered.iter().any(|choice| choice.pick == Pick::Form(ValueForm::Record)));
        assert!(
            !offered
                .iter()
                .any(|choice| matches!(choice.pick, Pick::Form(ValueForm::Call | ValueForm::Read))),
            "Emit grammar permits record payloads; expressions remain available inside its fields"
        );
        for pick in [Pick::Form(ValueForm::Record), Pick::Field("count".into())] {
            let prior = draft.clone();
            apply_pick(&mut Rc::make_mut(&mut draft.state).root, &pick, types, &prior).unwrap();
        }
        let fields = choices(&draft, types);
        for form in [ValueForm::Call, ValueForm::Read] {
            assert!(fields.iter().any(|choice| choice.pick == Pick::Form(form)), "{fields:?}");
        }
    });
}

#[test]
fn container_record_shapes_remain_separate_choices_and_keep_their_fields() {
    let (editor, mut draft, mut context) = fixture();
    let short = Type::record([("x".into(), Type::Length)]);
    let wide = Type::record([("x".into(), Type::Length), ("width".into(), Type::Length)]);
    context = argument_hole(
        &crate::check::CallParameters {
            next: vec![SigType::Plain(short.clone()), SigType::Plain(wide.clone())],
            ..Default::default()
        },
        &context,
    )
    .unwrap();
    crate::check::with_editor_context(editor.document(), |types| {
        Rc::make_mut(&mut draft.state).root = form_part(ValueForm::Record, &context, types).unwrap();
        let offered = choices(&draft, types);
        for shape in [&short, &wide] {
            assert!(
                offered.iter().any(|choice| choice.pick == Pick::Field(shape.to_string())),
                "{offered:?}"
            );
        }
        let prior = draft.clone();
        apply_pick(&mut Rc::make_mut(&mut draft.state).root, &Pick::Field(wide.to_string()), types, &prior)
            .unwrap();
        let fields = choices(&draft, types);
        assert!(fields.iter().any(|choice| choice.pick == Pick::Field("width".into())));
    });
}

#[test]
fn container_list_shapes_keep_the_selected_item_type() {
    let (editor, mut draft, mut context) = fixture();
    let numbers = Type::list(Type::Number);
    let texts = Type::list(Type::Text);
    context = argument_hole(
        &crate::check::CallParameters {
            next: vec![SigType::Plain(numbers.clone()), SigType::Plain(texts.clone())],
            ..Default::default()
        },
        &context,
    )
    .unwrap();
    crate::check::with_editor_context(editor.document(), |types| {
        Rc::make_mut(&mut draft.state).root = form_part(ValueForm::List, &context, types).unwrap();
        let offered = choices(&draft, types);
        for shape in [&numbers, &texts] {
            assert!(
                offered.iter().any(|choice| choice.pick == Pick::Field(shape.to_string())),
                "{offered:?}"
            );
        }
        for pick in [Pick::Field(texts.to_string()), Pick::AddItem] {
            let prior = draft.clone();
            apply_pick(&mut Rc::make_mut(&mut draft.state).root, &pick, types, &prior).unwrap();
        }
        assert_eq!(draft.expected_type(), Some(&Type::Text));
    });
}
