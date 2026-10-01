//! Completion rejects incompatible shapes before enumerating their contents.

#![allow(clippy::unwrap_used, clippy::panic)]

use super::*;
use crate::editor::{Page, Query, ThingRef};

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
fn parse_formats_remain_separate_literal_continuations() {
    let (editor, draft, context) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let params = parameters(
            &draft,
            types,
            &EditorScope::default(),
            &Callable::Function("parse".into()),
            &[Value::Text("".into())],
        );
        let context = argument_hole(&params, &context).unwrap();
        let values = literals(&draft, &context, types);
        for name in ["markdown", "numeric", "email", "url", "hex-color", "symbol-name", "json"] {
            assert!(values.contains(&Candidate::Value(Value::Symbol(name.into()))), "{name}: {params:?}");
        }
    });
}

fn text_call_prefix(literal: bool) -> (Editor, ValueDraft) {
    let files = [
        (
            "package.dsn".into(),
            b"desen 1\n\npackage acme/text-calls\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec(),
        ),
        ("pages/work.dsn".into(), b"page work\n\nthing root\n  state.local: { $label = \"x\" }\n".to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    let line =
        LineRef::new(&ThingRef { page: Page::new("work"), path: vec!["root".into()] }, "content.text.value");
    let mut draft = editor.begin_value(&line).unwrap();
    let Part::Hole(context) = &draft.state.root else { panic!() };
    let context = context.clone();
    let item = Hole { ty: crate::check::editor_interpolation_type(), whole: false, ..context.clone() };
    Rc::make_mut(&mut draft.state).root = Part::Text {
        context,
        item: item.clone(),
        closed: true,
        items: vec![Part::Call {
            target: Callable::Function("parse".into()),
            arguments: vec![Part::Value(if literal {
                Value::Text("x".into())
            } else {
                expr(Node::Var { name: "label".into() })
            })],
            closed: false,
            context: item,
        }],
    };
    (editor, draft)
}

#[test]
fn an_unprintable_call_prefix_does_not_search_later_arguments() {
    let (editor, draft) = text_call_prefix(true);
    crate::check::with_editor_context(editor.document(), |types| {
        WITNESSES.with(|count| count.set(0));
        assert!(!completions(
            &draft,
            &draft.state.root,
            types,
            &initial_scope(&draft),
            &mut Search::default(),
            &mut |value| locally_valid(&editor, &draft, &value)
        ));
        WITNESSES.with(|count| {
            assert_eq!(
                count.get(),
                1,
                "a text literal inside an interpolation cannot be repaired by later arguments"
            )
        });
    });
}

#[test]
fn a_printable_read_call_prefix_keeps_its_future_arguments() {
    let (editor, draft) = text_call_prefix(false);
    let original = draft.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(completions(
            &draft,
            &draft.state.root,
            types,
            &initial_scope(&draft),
            &mut Search::default(),
            &mut |value| locally_valid(&editor, &draft, &value)
        ));
    });
    assert_eq!(draft, original);
}

#[test]
fn a_call_keeps_an_empty_tuple_matchs_future_subjects_and_arms() {
    let (editor, mut draft, context) = fixture();
    let tuple = Part::Control(Box::new(control::Control::TupleSubject {
        items: vec![],
        context: Hole { ty: Type::Any, ..context.clone() },
        closed: false,
    }));
    let subject = control::Subject::Tuple(Box::new(tuple));
    let argument = Part::Control(Box::new(control::Control::Match {
        subject,
        arms: vec![],
        context: context.clone(),
        closed: false,
    }));
    Rc::make_mut(&mut draft.state).root = Part::Call {
        target: Callable::Function("sqrt".into()),
        arguments: vec![argument],
        closed: false,
        context,
    };
    let before = draft.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(completions(
            &draft,
            &draft.state.root,
            types,
            &initial_scope(&draft),
            &mut Search::default(),
            &mut |value| locally_valid(&editor, &draft, &value)
        ));
    });
    assert_eq!(draft, before);
}

#[test]
fn generic_symbol_name_probes_keep_authored_closed_result_domains() {
    let (editor, draft, context) = fixture();
    let context = Hole {
        ty: Type::Any,
        whole: false,
        result_hints: vec![Type::list(Type::record([("kind".into(), Type::symbols(["page", "template"]))]))],
        ..context
    };
    let part = Part::SymbolName(context);
    let original = part.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(completions(
            &draft,
            &part,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| value == Value::symbol("page")
        ));
        assert!(!completions(
            &draft,
            &part,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| value == Value::symbol("unwritten-choice")
        ));
        assert!(
            !symbols::choices(&draft).iter().any(|c| c.pick == Pick::Name("page".into())),
            "outer domains guide existence, not the public generated-name rule"
        );
    });
    assert_eq!(part, original);
}

#[test]
fn an_unconstrained_symbol_name_keeps_its_fresh_name_witness() {
    let (editor, draft, context) = fixture();
    let context = Hole { ty: Type::Symbol, ..context };
    crate::check::with_editor_context(editor.document(), |types| {
        let fresh = Value::symbol(&symbols::fresh_name(&draft));
        assert!(completions(
            &draft,
            &Part::SymbolName(context.clone()),
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| value == fresh
        ));
    });
}

#[test]
fn a_json_number_call_can_be_witnessed_without_implicit_calls_or_a_headless_locale() {
    let (editor, _, _) = fixture();
    let line =
        LineRef::new(&ThingRef { page: Page::new("work"), path: vec!["root".into()] }, "geometry.position.x");
    let mut draft = editor.begin_value(&line).unwrap();
    let Part::Hole(context) = &draft.state.root else { panic!() };
    let context = Hole { ty: Type::Number, ..context.clone() };
    Rc::make_mut(&mut draft.state).root =
        Part::Call { target: Callable::Function("parse".into()), arguments: vec![], closed: false, context };
    let expected =
        expr(Node::Call { function: "parse".into(), args: vec![Value::text("0"), Value::symbol("json")] });
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(completions(
            &draft,
            &draft.state.root,
            types,
            &initial_scope(&draft),
            &mut Search::default(),
            &mut |value| value == expected && locally_valid(&editor, &draft, &value)
        ));
    });
}

#[test]
fn a_fully_selected_unsupported_format_cannot_fold_to_a_present_result() {
    let (editor, draft, context) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let params = parameters(
            &draft,
            types,
            &EditorScope::default(),
            &Callable::Function("parse".into()),
            &[Value::text("42"), Value::symbol("numeric")],
        );
        assert!(params.unfoldable);
        let params =
            parameters(&draft, types, &EditorScope::default(), &Callable::Function("parse".into()), &[]);
        assert!(!params.unfoldable, "future supported literal formats remain open");
        assert!(argument_hole(&params, &context).is_some());
    });
}

#[test]
fn a_fixed_runtime_argument_cannot_acquire_a_constant_result_from_future_arguments() {
    let (editor, draft) = text_call_prefix(false);
    crate::check::with_editor_context(editor.document(), |types| {
        let read = expr(Node::Var { name: "label".into() });
        for function in ["time", "parse"] {
            let args = parameters(
                &draft,
                types,
                &EditorScope::default(),
                &Callable::Function(function.into()),
                std::slice::from_ref(&read),
            );
            assert!(!args.constant_arguments, "{function} has a fixed runtime argument");
            let open =
                parameters(&draft, types, &EditorScope::default(), &Callable::Function(function.into()), &[]);
            assert!(open.constant_arguments, "{function} still has a future literal argument");
        }
    });
}

fn conditional_time_argument(optional: bool) -> (Editor, ValueDraft) {
    let (editor, _, _) = fixture();
    let thing = ThingRef { page: Page::new("work"), path: vec!["root".into()] };
    let local = if optional { "$when: time?" } else { "$when: time = time(\"2026-01-01T00:00:00Z\")" };
    let editor = editor
        .apply(&Command::Set(
            LineRef::new(&thing, "state.local"),
            crate::syntax::parse_value("state.local", &format!("{{ {local} }}")).unwrap(),
        ))
        .unwrap();
    let mut draft = editor.begin_value(&LineRef::new(&thing, "interaction.pointer.click")).unwrap();
    for label in ["<set>", "$when", "<call>", "time", "add item"] {
        let choices = editor.options(&Query::ValuePart(draft.clone()));
        let pick = &choices.iter().find(|c| c.label == label).unwrap().pick;
        draft = editor.choose_value(&draft, pick).unwrap();
    }
    crate::check::with_editor_context(editor.document(), |types| {
        let original = draft.clone();
        apply_pick(
            &mut Rc::make_mut(&mut draft.state).root,
            &Pick::Form(ValueForm::Conditional),
            types,
            &original,
        )
        .unwrap();
    });
    (editor, draft)
}

#[test]
fn a_conditional_argument_cannot_search_for_a_constant_present_result() {
    let (editor, draft) = conditional_time_argument(false);
    crate::check::with_editor_context(editor.document(), |types| {
        WITNESSES.with(|count| count.set(0));
        assert!(!completions(
            &draft,
            &draft.state.root,
            types,
            &initial_scope(&draft),
            &mut Search::default(),
            &mut |value| locally_valid(&editor, &draft, &value)
        ));
        let count = WITNESSES.with(|count| count.get());
        assert!(count <= 4, "an impossible constant grammar searched {count} branch witnesses");
    });
}

#[test]
fn an_optional_result_keeps_its_nonconstant_conditional_argument() {
    let (editor, draft) = conditional_time_argument(true);
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(completions(
            &draft,
            &draft.state.root,
            types,
            &initial_scope(&draft),
            &mut Search::default(),
            &mut |value| locally_valid(&editor, &draft, &value)
        ));
    });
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
            record_only: true,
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

#[test]
fn constant_call_completion_uses_the_checkers_constant_grammar() {
    let (editor, draft, mut context) = fixture();
    context.constant = true;
    context.ty = Type::Time;
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(!complete_call(
            &draft,
            &Callable::Function("now".into()),
            &[],
            false,
            &context,
            false,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |_| true,
        ));
    });
}

#[test]
fn constant_call_completion_rejects_required_lambdas_but_keeps_omission() {
    let (editor, draft, mut context) = fixture();
    context.constant = true;
    context.ty = Type::Any;
    crate::check::with_editor_context(editor.document(), |types| {
        let call = |name: &str| {
            complete_call(
                &draft,
                &Callable::Function(name.into()),
                &[],
                false,
                &context,
                false,
                types,
                &EditorScope::default(),
                &mut Search::default(),
                &mut |_| true,
            )
        };
        assert!(!call("find"), "a required lambda cannot be a constant argument");
        assert!(call("sum"), "an optional selector can remain omitted");
    });
}

#[test]
fn constant_initializer_result_probe_checks_types_without_asserting_a_constant_value() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let line = draft.line();
        let fits = |ty: &Type| {
            crate::check::editor_result_fits(
                types,
                &line.thing.identity(),
                "structure.parameters",
                &EditorScope::default(),
                ty,
                |value| {
                    expr(Node::Declarations {
                        entries: vec![crate::syntax::node::DeclEntry {
                            name: "start".into(),
                            ty: Some(expr(Node::TBuiltin { name: "time".into(), args: Vec::new() })),
                            value: Some(value),
                            key: None,
                        }],
                    })
                },
            )
        };
        assert!(fits(&Type::Time));
        assert!(!fits(&Type::Number));
    });
    let value = crate::syntax::parse_value("structure.parameters", "{ $start: time = now() }").unwrap();
    let line = LineRef::new(&draft.line().thing, "structure.parameters");
    assert!(!editor.offered(&Command::Set(line, value)), "real defaults still require a constant");
}

#[test]
fn unbound_tree_result_domain_preserves_its_object_kind_without_a_concrete_record() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        for name in ["tree-insert", "tree-flatten", "tree-find"] {
            let params =
                parameters(&draft, types, &EditorScope::default(), &Callable::Function(name.into()), &[]);
            assert!(!params.results.is_empty(), "{name}");
            assert_eq!(
                params.result_kind,
                Some(if name == "tree-flatten" {
                    crate::types::KindClass::List
                } else {
                    crate::types::KindClass::Object
                }),
                "{name}"
            );
            if name == "tree-insert" {
                assert!(params.results.contains(&Type::Any), "the concrete R remains unbound");
            }
        }
    });
}

#[test]
fn constant_result_probe_keeps_fold_narrowing_and_rejects_optional_parameter_defaults() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let line = draft.line();
        let fits = |optional: bool| {
            crate::check::editor_result_fits(
                types,
                &line.thing.identity(),
                "structure.parameters",
                &EditorScope::default(),
                &Type::Number,
                |value| {
                    let ty = expr(Node::TBuiltin { name: "number".into(), args: Vec::new() });
                    expr(Node::Declarations {
                        entries: vec![crate::syntax::node::DeclEntry {
                            name: "amount".into(),
                            ty: Some(if optional { expr(Node::TOptional { ty }) } else { ty }),
                            value: Some(expr(Node::Call {
                                function: "first".into(),
                                args: vec![Value::list(vec![value])],
                            })),
                            key: None,
                        }],
                    })
                },
            )
        };
        assert!(fits(false), "first([sqrt(1)]) can fold to a present number");
        assert!(!fits(true), "an optional parameter cannot have a default");
    });
    let value =
        crate::syntax::parse_value("structure.parameters", "{ $amount: number = first([sqrt(1)]) }").unwrap();
    let editor = editor
        .apply(&Command::Set(LineRef::new(&draft.line().thing, "structure.screen"), Value::Boolean(true)))
        .unwrap();
    let result =
        editor.judge(&Command::Set(LineRef::new(&draft.line().thing, "structure.parameters"), value));
    assert!(result.is_ok(), "{result:#?}");
}

#[test]
fn absent_call_results_do_not_search_for_an_inhabitant_of_never() {
    let (editor, draft, mut context) = fixture();
    context.constant = true;
    context.ty = Type::Expr;
    crate::check::with_editor_context(editor.document(), |types| {
        let mut search = Search::default();
        assert!(!complete_call(
            &draft,
            &Callable::Function("put".into()),
            &[Part::Value(Value::None)],
            false,
            &context,
            false,
            types,
            &EditorScope::default(),
            &mut search,
            &mut |_| true,
        ));
        assert!(
            !search.deferred.get(),
            "a known absent result cannot become an expression at a greater call depth"
        );
    });
}

#[test]
fn object_result_probe_discards_failed_overload_trials() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let line = draft.line();
        assert!(crate::check::editor_object_result_fits(
            types,
            &line.thing.identity(),
            &line.key,
            &EditorScope::default(),
            |value| expr(Node::Call {
                function: "index-of".into(),
                args: vec![Value::list(vec![value.clone()]), value],
            })
        ));
    });
}

#[test]
fn constant_call_prefix_can_reuse_its_completed_argument_as_a_witness() {
    let (editor, draft, mut context) = fixture();
    context.constant = true;
    context.ty = Type::Time;
    crate::check::with_editor_context(editor.document(), |types| {
        let source = crate::syntax::parse_value("state.local", "time(\"2026-01-01\")").unwrap();
        assert!(complete_call(
            &draft,
            &Callable::Function("put".into()),
            &[Part::Value(source), Part::Value(Value::list(Vec::new()))],
            false,
            &context,
            false,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |_| true
        ));
    });
}

#[test]
fn constant_call_completion_rejects_owner_context() {
    let (editor, draft, mut context) = fixture();
    context.constant = true;
    context.ty = Type::Text;
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(!complete_call(
            &draft,
            &Callable::Function("format-shortcut".into()),
            &[Part::Value(Value::text("A"))],
            true,
            &context,
            false,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |_| true,
        ));
        assert!(
            complete_call(
                &draft,
                &Callable::Function("lower".into()),
                &[Part::Value(Value::text("A"))],
                true,
                &context,
                false,
                types,
                &EditorScope::default(),
                &mut Search::default(),
                &mut |_| true,
            ),
            "the declared result of an unsupported pure function remains Text"
        );
    });
}

#[test]
fn serialized_result_probes_keep_transforms_and_constant_value_availability_separate() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let line = draft.line();
        let probe = |may_fold, domain, transform| {
            crate::check::editor_expression_result_fits(
                types,
                &line.thing.identity(),
                &line.key,
                &EditorScope::default(),
                &Type::Text,
                (&Type::Time, false),
                may_fold,
                domain,
                |value| {
                    expr(Node::Call {
                        function: "time".into(),
                        args: vec![if transform {
                            expr(Node::Call { function: "replace".into(), args: vec![value, hole(), hole()] })
                        } else {
                            value
                        }],
                    })
                },
            )
        };
        assert!(probe(true, None, false));
        for domain in [crate::value::TextDomain::Json, crate::value::TextDomain::DesenSource] {
            assert!(!probe(true, Some(domain), false));
            assert!(probe(true, Some(domain), true), "a transform can produce different text");
        }
        assert!(!probe(false, None, true), "another hole cannot make an unavailable result foldable");
        assert!(probe(true, None, true));
    });
}

#[test]
fn nested_call_arguments_keep_the_authored_outer_result_shape() {
    let (_, _, mut context) = fixture();
    let shape = Type::list(Type::record([("title".into(), Type::Text)]));
    context.ty = Type::list(Type::Any);
    context.result_hints = vec![shape.clone()];
    let parameters =
        crate::check::CallParameters { next: vec![SigType::Plain(Type::Any)], ..Default::default() };
    let hole = argument_hole(&parameters, &context).unwrap();
    assert_eq!(hole.ty, Type::Any, "the source argument remains unrestricted");
    assert!(hole.result_hints.contains(&shape));
    assert!(hole.result_hints.contains(&context.ty));
}

#[test]
fn generic_lambda_values_can_witness_the_authored_collection_element_shape() {
    let (editor, draft, mut context) = fixture();
    let shape = Type::record([("title".into(), Type::Text), ("count".into(), Type::Number)]);
    context.ty = Type::Any;
    context.result_hints = vec![Type::list(shape.clone())];
    crate::check::with_editor_context(editor.document(), |types| {
        let mut search = Search { types: vec![Type::Any], ..Search::default() };
        let accepted = completions(
            &draft,
            &Part::Hole(context),
            types,
            &EditorScope::default(),
            &mut search,
            &mut |value| {
                crate::check::editor_infer(
                    types,
                    &draft.line().thing.identity(),
                    &draft.line().key,
                    &EditorScope::default(),
                    &value,
                )
                .is_some_and(|read| assignable(&read.ty, &shape, types))
            },
        );
        assert!(accepted, "required record fields are built from real value choices");
    });
}

#[test]
fn open_record_result_witnesses_preserve_the_authored_prefix_and_closed_boundary() {
    let (editor, draft, mut context) = fixture();
    let shape = Type::record([("title".into(), Type::Text), ("count".into(), Type::Number)]);
    context.ty = Type::Any;
    context.result_hints = vec![Type::list(shape.clone())];
    context.whole = false;
    let mut open = open_records::OpenRecord::new(context, Type::Any, false);
    open.apply(&Pick::AddItem).unwrap();
    open.apply(&Pick::Name("extra".into())).unwrap();
    *open.expression_mut().unwrap() = Part::Value(Value::text("preserved"));
    crate::check::with_editor_context(editor.document(), |types| {
        let mut accepts = |value: Value| {
            matches!(&value, Value::Record(fields) if fields.get("extra") == Some(&Value::text("preserved")))
                && crate::check::editor_infer(
                    types,
                    &draft.line().thing.identity(),
                    &draft.line().key,
                    &EditorScope::default(),
                    &value,
                )
                .is_some_and(|read| assignable(&read.ty, &shape, types))
        };
        assert!(open_records::complete(
            &draft,
            &open,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut accepts
        ));
        open.apply(&Pick::Finish).unwrap();
        assert!(!open_records::complete(
            &draft,
            &open,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut accepts
        ));
    });
}

#[test]
fn open_map_result_witnesses_keep_the_selected_item_domain() {
    let (editor, draft, mut context) = fixture();
    let shape = Type::record([("count".into(), Type::Number)]);
    context.ty = Type::Any;
    context.whole = false;
    context.result_hints = vec![shape.clone()];
    crate::check::with_editor_context(editor.document(), |types| {
        for (item, expected) in [(Type::Text, false), (Type::Any, true), (Type::Number, true)] {
            let open = open_records::OpenRecord::new(context.clone(), item, true);
            let accepted = open_records::complete(
                &draft,
                &open,
                types,
                &EditorScope::default(),
                &mut Search::default(),
                &mut |value| {
                    matches!(&value, Value::Record(fields)
                        if fields.get("count") == Some(&Value::Number(0.0)))
                },
            );
            assert_eq!(accepted, expected, "the authored map item type remains a constraint");
        }
    });
}

#[test]
fn required_lambda_optional_results_do_not_search_for_a_constant_present_value() {
    let (editor, draft, mut context) = fixture();
    context.ty = Type::list(Type::Any);
    context.whole = false;
    crate::check::with_editor_context(editor.document(), |types| {
        let mut search = Search::default();
        assert!(!complete_call(
            &draft,
            &Callable::Function("tree-path".into()),
            &[],
            false,
            &context,
            false,
            types,
            &EditorScope::default(),
            &mut search,
            &mut |_| true,
        ));
        assert!(!search.deferred.get(), "a required lambda cannot make this result constant");
        context.ty = Type::Any;
        assert!(
            complete_call(
                &draft,
                &Callable::Function("tree-path".into()),
                &[
                    Part::Value(record([(
                        "children".into(),
                        Value::list(vec![record([("children".into(), Value::list(Vec::new()))])]),
                    )])),
                    Part::Value(expr(Node::Lambda {
                        params: vec!["node".into()],
                        body: Value::Boolean(true),
                    })),
                ],
                true,
                &context,
                false,
                types,
                &EditorScope::default(),
                &mut Search::default(),
                &mut |_| true,
            ),
            "the optional result remains available in a compatible context"
        );
    });
}

#[test]
fn nested_any_result_hints_cannot_escape_a_maps_actual_item_type() {
    let (editor, draft, mut context) = fixture();
    context.ty = Type::Any;
    context.whole = false;
    context.result_hints = vec![Type::record([("count".into(), Type::list(Type::Any))])];
    crate::check::with_editor_context(editor.document(), |types| {
        for (item, expected) in [(Type::list(Type::Text), false), (Type::list(Type::Number), true)] {
            let open = open_records::OpenRecord::new(context.clone(), item, true);
            let accepted = open_records::complete(
                &draft,
                &open,
                types,
                &EditorScope::default(),
                &mut Search::default(),
                &mut |value| {
                    matches!(&value, Value::Record(fields)
                    if fields.get("count") == Some(&Value::list(vec![Value::Number(0.0)])))
                },
            );
            assert_eq!(accepted, expected, "private hints must construct an actual item expression");
        }
    });
}

#[test]
fn typed_hole_witnesses_can_follow_real_member_reads() {
    let (editor, draft, mut context) = fixture();
    let editor = editor
        .apply(&Command::Set(
            LineRef::new(&draft.line().thing, "state.local"),
            crate::syntax::parse_value(
                "state.local",
                "{ $data: { values: map<number> } = { values: { first: 2 } } }",
            )
            .unwrap(),
        ))
        .unwrap();
    let wanted = crate::syntax::parse_value("state.derived", "$data.values").unwrap();
    context.ty = Type::Map(Box::new(Type::Number));
    context.whole = false;
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(
            completions(
                &draft,
                &Part::Hole(context),
                types,
                &EditorScope::default(),
                &mut Search::default(),
                &mut |value| value == wanted,
            ),
            "member navigation is a real value choice, including inside conditional branches"
        );
    });
}

#[test]
fn an_incompatible_conditional_prefix_does_not_search_its_other_branch() {
    let (editor, mut draft, context) = fixture();
    Rc::make_mut(&mut draft.state).root = Part::Conditional {
        condition: Box::new(Part::Value(Value::Boolean(true))),
        then: Box::new(Part::Value(record([("amount".into(), Value::Number(1.0))]))),
        otherwise: Box::new(Part::Hole(Hole { whole: false, ..context })),
    };
    crate::check::with_editor_context(editor.document(), |types| {
        WITNESSES.with(|count| count.set(0));
        assert!(!completions(
            &draft,
            &draft.state.root,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| locally_valid(&editor, &draft, &value),
        ));
        WITNESSES.with(|count| {
            assert_eq!(count.get(), 3, "a known record branch cannot satisfy this numeric property")
        });
    });
    let (editor, mut draft, context) = fixture();
    Rc::make_mut(&mut draft.state).root = Part::Conditional {
        condition: Box::new(Part::Value(Value::Boolean(true))),
        then: Box::new(Part::Value(Value::Number(0.5))),
        otherwise: Box::new(Part::Hole(Hole { whole: false, ..context })),
    };
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(
            completions(
                &draft,
                &draft.state.root,
                types,
                &EditorScope::default(),
                &mut Search::default(),
                &mut |value| locally_valid(&editor, &draft, &value),
            ),
            "compatible branches still pass the real whole command checker"
        );
    });
}

#[test]
fn typed_holes_keep_real_any_reads_available_for_the_whole_checker() {
    let (editor, mut draft, context) = fixture();
    let editor = editor
        .apply(&Command::Set(
            LineRef::new(&draft.line().thing, "state.local"),
            crate::syntax::parse_value("state.local", "{ $data: { unknown: any } = { unknown: 0 } }")
                .unwrap(),
        ))
        .unwrap();
    let body = Part::Hole(Hole {
        ty: Type::record([("amount".into(), Type::Number)]),
        whole: false,
        ..context.clone()
    });
    Rc::make_mut(&mut draft.state).root = Part::Call {
        target: Callable::Function("sum".into()),
        arguments: vec![
            Part::Value(Value::list(vec![Value::Number(1.0)])),
            Part::Lambda { parameters: vec![("element".into(), Type::Number)], body: Box::new(body.clone()) },
        ],
        closed: false,
        context,
    };
    let wanted = crate::syntax::parse_value("state.derived", "$data.unknown").unwrap();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(
            completions(
                &draft,
                &body,
                types,
                &active_scope(&draft.state.root, &draft),
                &mut Search::default(),
                &mut |value| {
                    if value != wanted {
                        return false;
                    }
                    let mut root = draft.state.root.clone();
                    *root.active_mut().unwrap() = Part::Value(value);
                    locally_valid(&editor, &draft, &root.value())
                },
            ),
            "a real Any read can fit both contexts; a private shape hint must not remove it"
        );
    });
}

#[test]
fn lambda_holes_use_their_signature_even_after_a_never_value_hole() {
    let (editor, draft, mut context) = fixture();
    context.ty = Type::Never;
    context.whole = false;
    context.functions = vec![(Type::Number, Type::Number)];
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(
            completions(
                &draft,
                &Part::Hole(context),
                types,
                &EditorScope::default(),
                &mut Search { types: vec![Type::Never], ..Search::default() },
                &mut |value| {
                    if !matches!(value.as_node(), Some(Node::Lambda { .. })) {
                        return false;
                    }
                    let call = expr(Node::Call {
                        function: "sum".into(),
                        args: vec![Value::list(vec![Value::Number(1.0)]), value],
                    });
                    locally_valid(&editor, &draft, &call)
                },
            ),
            "Never describes absent plain alternatives, not an impossible lambda signature"
        );
    });
}

fn authored_read_fixture(source: &str) -> (Editor, ValueDraft, Hole, Value) {
    let (editor, draft, context) = fixture();
    let line = LineRef::new(&draft.line().thing, "state.local");
    let value = crate::syntax::parse_value("state.local", source).unwrap();
    let editor = editor.apply(&Command::Set(line, value)).unwrap();
    assert!(editor.errors().is_empty());
    let draft = editor.begin_value(draft.line()).unwrap();
    let context = Hole { ty: Type::Any, whole: false, ..context };
    let data = expr(Node::Var { name: "data".into() });
    (editor, draft, context, data)
}

fn member(target: &Value, name: &str) -> Value {
    expr(Node::Member { target: target.clone(), name: name.into() })
}

#[test]
fn shallow_read_witnesses_precede_incompatible_deeper_subtrees() {
    let (editor, draft, context, data) = authored_read_fixture(
        "{ $data: { deep: { text: text }, value: number } = { deep: { text: \"unused\" }, value: 0.5 } }",
    );
    crate::check::with_editor_context(editor.document(), |types| {
        let mut candidates = Vec::new();
        let accepted = complete_read(
            &draft,
            Some(&data),
            &context,
            false,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| {
                candidates.push(value.clone());
                locally_valid(&editor, &draft, &numeric_lambda(value))
            },
        );
        assert!(accepted, "the authored shallow number completes the actual numeric call");
        assert_eq!(
            candidates,
            vec![member(&data, "deep"), member(&data, "value")],
            "a deeper incompatible text must not be searched before the shallow valid sibling"
        );
    });
}

#[test]
fn same_typed_read_siblings_keep_independent_path_histories() {
    let (editor, draft, context, data) = authored_read_fixture(
        "{ $data: { left: { value: number }, right: { value: number } } = { left: { value: 0 }, right: { value: 0.5 } } }",
    );
    crate::check::with_editor_context(editor.document(), |types| {
        let mut candidates = Vec::new();
        assert!(!complete_read(
            &draft,
            Some(&data),
            &context,
            false,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| {
                candidates.push(value);
                false
            },
        ));
        assert!(candidates.contains(&member(&member(&data, "left"), "value")));
        assert!(candidates.contains(&member(&member(&data, "right"), "value")));
    });
}

#[test]
fn terminal_reads_are_tried_before_repeated_type_navigation_is_pruned() {
    let (editor, draft, context, data) = authored_read_fixture(
        "{ $data: { left: { value: number }, right: { value: number } } = { left: { value: 0 }, right: { value: 0.5 } } }",
    );
    crate::check::with_editor_context(editor.document(), |types| {
        let mut search =
            Search { types: vec![Type::record([("value".into(), Type::Number)])], ..Search::default() };
        let mut candidates = Vec::new();
        assert!(!complete_read(
            &draft,
            Some(&data),
            &context,
            false,
            types,
            &EditorScope::default(),
            &mut search,
            &mut |value| {
                candidates.push(value);
                false
            },
        ));
        assert_eq!(candidates, vec![member(&data, "left"), member(&data, "right")]);
    });
}

#[test]
fn numeric_binary_prefixes_do_not_search_for_an_object_in_their_other_operand() {
    let (editor, old, context) = fixture();
    let line = LineRef::new(&old.line().thing, "appearance.border");
    let mut draft = editor.begin_value(&line).unwrap();
    let Part::Hole(result) = &draft.state.root else { panic!() };
    let result = result.clone();
    let any = Hole { ty: Type::Any, whole: false, ..context };
    let binary = Part::Binary {
        operator: BinaryOp::Add,
        left: Box::new(Part::Value(Value::Number(0.0))),
        right: Box::new(Part::Hole(any.clone())),
        context: any.clone(),
    };
    Rc::make_mut(&mut draft.state).root = Part::Call {
        target: Callable::Function("first".into()),
        arguments: vec![Part::Call {
            target: Callable::Function("map".into()),
            arguments: vec![
                Part::Value(Value::list(vec![Value::Number(1.0)])),
                Part::Lambda {
                    parameters: vec![("element".into(), Type::Number)],
                    body: Box::new(binary.clone()),
                },
            ],
            closed: true,
            context: Hole { ty: Type::list(Type::Any), ..any },
        }],
        closed: true,
        context: result,
    };
    crate::check::with_editor_context(editor.document(), |types| {
        WITNESSES.with(|count| count.set(0));
        assert!(!completions(
            &draft,
            &binary,
            types,
            &active_scope(&draft.state.root, &draft),
            &mut Search::default(),
            &mut |value| {
                let root = witness_part(&draft, &binary, Part::Value(value));
                locally_valid(&editor, &draft, &root.value())
            },
        ));
        WITNESSES.with(|count| {
            assert_eq!(count.get(), 2, "the numeric prefix cannot make the mapped object result");
        });
    });
}

#[test]
fn whole_binary_prefix_probes_keep_the_other_operands_real_result_alternatives() {
    let (editor, old, context) = fixture();
    let line = LineRef::new(&old.line().thing, "content.text.value");
    let mut draft = editor.begin_value(&line).unwrap();
    let Part::Hole(result) = &draft.state.root else { panic!() };
    let result = result.clone();
    let binary = Part::Binary {
        operator: BinaryOp::Add,
        left: Box::new(Part::Value(Value::Duration(1.0))),
        right: Box::new(Part::Hole(Hole { ty: Type::Any, whole: false, ..context })),
        context: Hole { ty: Type::Any, whole: false, ..result.clone() },
    };
    Rc::make_mut(&mut draft.state).root = Part::Call {
        target: Callable::Function("format-time".into()),
        arguments: vec![binary, Part::Value(Value::symbol("date"))],
        closed: true,
        context: result,
    };
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(
            result_fits_with(&draft, types, &active_scope(&draft.state.root, &draft), &Type::Any, |_| hole(),),
            "duration + time is a real alternative; the unresolved operand must remain unresolved"
        );
    });
}

#[test]
fn an_unfinished_call_does_not_mask_an_independent_property_type_error() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let fits = |ty: &Type| {
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "state.derived",
                &EditorScope::default(),
                ty,
                |value| {
                    let parsed = crate::syntax::parse_value(
                        "state.derived",
                        "{ $paint: { width: length, color: color } = { width: 1, color: #000000 } }",
                    )
                    .unwrap();
                    let Node::Declarations { entries } = parsed.as_node().unwrap() else { panic!() };
                    let mut entry = entries[0].clone();
                    entry.value = Some(record([
                        ("width".into(), value),
                        (
                            "color".into(),
                            expr(Node::Call { function: "rgb".into(), args: vec![Value::Number(0.0)] }),
                        ),
                    ]));
                    expr(Node::Declarations { entries: vec![entry] })
                },
            )
        };
        assert!(!fits(&Type::Boolean), "an unfinished color call cannot repair a boolean width");
        assert!(fits(&Type::Length), "the same color call still accepts real future arguments");
    });
}

fn derived_rows(value: Value) -> Value {
    let parsed = crate::syntax::parse_value("state.derived", "{ $rows: list<{ name: text }> = [] }").unwrap();
    let Node::Declarations { entries } = parsed.as_node().unwrap() else { panic!() };
    let mut entry = entries[0].clone();
    entry.value = Some(value);
    expr(Node::Declarations { entries: vec![entry] })
}

#[test]
fn an_unfinished_sort_keeps_the_type_bound_by_its_list_prefix() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let fits = |ty: &Type| {
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "state.derived",
                &EditorScope::default(),
                ty,
                |value| {
                    derived_rows(expr(Node::Call {
                        function: "sort".into(),
                        args: vec![expr(Node::Call {
                            function: "map".into(),
                            args: vec![
                                Value::list(vec![Value::Number(1.0)]),
                                expr(Node::Lambda { params: vec!["element".into()], body: value }),
                            ],
                        })],
                    }))
                },
            )
        };
        assert!(!fits(&Type::Boolean), "a future sort key cannot change list<boolean> into rows");
        assert!(fits(&Type::record([("name".into(), Type::Text)])));
    });
}

#[test]
fn unfinished_calls_keep_result_variables_that_future_arguments_can_bind_open() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "state.derived",
                &EditorScope::default(),
                &Type::list(Type::Number),
                |value| derived_rows(expr(Node::Call { function: "map".into(), args: vec![value] })),
            ),
            "the future map lambda can supply the authored row result"
        );
        assert!(
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "geometry.size.width",
                &EditorScope::default(),
                &Type::Number,
                |value| expr(Node::Call { function: "min".into(), args: vec![value] }),
            ),
            "a future length argument can widen the numeric result"
        );
    });
}

#[test]
fn unfinished_call_probes_preserve_normal_source_diagnostics() {
    let (editor, draft, _) = fixture();
    for (source, expected) in [("rgb(0)", "D2601"), ("rgb($element -> 0)", "D2604"), ("rgb(?)", "D6203")] {
        let value = crate::syntax::parse_value("appearance.fill.color", source).unwrap();
        let line = LineRef::new(&draft.line().thing, "appearance.fill.color");
        let mut changed = crate::editor::tree::Edit::new(editor.document());
        changed.run(&Command::Set(line, value)).unwrap();
        let errors = crate::editor::validity::Errors::of(&changed.document);
        assert!(errors.list().iter().any(|d| d.code == expected), "{source}: {:?}", errors.list());
    }
}

#[test]
fn unfinished_calls_remain_unknown_to_enclosing_constant_folds() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        for (key, source) in [
            ("existence.opacity", "contrast(rgb(0), #000000)"),
            ("content.text.value", "format-time(time(), date)"),
            ("content.text.value", "format-time(put() + 1ms, date)"),
            ("content.text.value", "format-time(first([make-time(), time(?)]), date)"),
        ] {
            let value = crate::syntax::parse_value(key, source).unwrap();
            assert!(
                crate::check::editor_result_fits(
                    types,
                    &draft.line().thing.identity(),
                    key,
                    &EditorScope::default(),
                    &Type::Any,
                    |_| value,
                ),
                "a real future continuation exists for {source}"
            );
        }
    });
}

#[test]
fn deferred_absence_and_unavailable_calls_cannot_become_present_from_other_holes() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(
            !crate::check::editor_expression_result_fits(
                types,
                &draft.line().thing.identity(),
                "existence.opacity",
                &EditorScope::default(),
                &Type::Any,
                (&Type::Number, false),
                true,
                None,
                |_| crate::syntax::parse_value("existence.opacity", "put(none)").unwrap(),
            ),
            "none cannot become never to fit a required numeric context"
        );
        for (key, source) in [
            ("existence.opacity", "round(put(none))"),
            ("content.text.value", "first([lower(), \"text\"])"),
            ("content.text.value", "format-time(time(replace(lower(), ?, ?)), date)"),
            ("content.text.value", "format-time(time(replace(format-shortcut(), ?, ?)), date)"),
        ] {
            let value = crate::syntax::parse_value(key, source).unwrap();
            let expected = if key == "existence.opacity" { Type::Number } else { Type::Text };
            assert!(
                !crate::check::editor_expression_result_fits(
                    types,
                    &draft.line().thing.identity(),
                    key,
                    &EditorScope::default(),
                    &Type::Any,
                    (&expected, false),
                    true,
                    None,
                    |_| value,
                ),
                "absence or an unavailable fold must remain unresolved: {source}"
            );
        }
        assert!(
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "content.text.value",
                &EditorScope::default(),
                &Type::Any,
                |_| crate::syntax::parse_value("content.text.value", "lower()").unwrap(),
            ),
            "an unavailable fold still has its declared nonoptional text type"
        );
    });
}

#[test]
fn a_boolean_binary_result_does_not_search_operands_for_a_numeric_lambda() {
    let (editor, mut draft, context) = fixture();
    let binary = Part::Binary {
        operator: BinaryOp::Eq,
        left: Box::new(Part::Hole(Hole { ty: Type::Any, whole: false, ..context.clone() })),
        right: Box::new(Part::Hole(Hole { ty: Type::Any, whole: false, ..context.clone() })),
        context: Hole { ty: Type::Any, whole: false, ..context.clone() },
    };
    Rc::make_mut(&mut draft.state).root = Part::Call {
        target: Callable::Function("sum".into()),
        arguments: vec![
            Part::Value(Value::list(vec![Value::Number(1.0)])),
            Part::Lambda {
                parameters: vec![("element".into(), Type::Number)],
                body: Box::new(binary.clone()),
            },
        ],
        closed: true,
        context,
    };
    crate::check::with_editor_context(editor.document(), |types| {
        WITNESSES.with(|count| count.set(0));
        assert!(!completions(
            &draft,
            &binary,
            types,
            &active_scope(&draft.state.root, &draft),
            &mut Search::default(),
            &mut |value| {
                let root = witness_part(&draft, &binary, Part::Value(value));
                locally_valid(&editor, &draft, &root.value())
            },
        ));
        WITNESSES.with(|count| assert_eq!(count.get(), 1, "every completion has a boolean result"));
    });
}

#[test]
fn typed_private_values_keep_a_generic_parents_known_result_type() {
    let (editor, draft, _) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let fits = |key: &str| {
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                key,
                &EditorScope::default(),
                &Type::Any,
                |value| expr(Node::Call { function: "min".into(), args: vec![value, Value::Number(0.0)] }),
            )
        };
        assert!(
            !fits("appearance.fill.color"),
            "the call result is number, even when its first value is any"
        );
        assert!(fits("existence.opacity"));
        assert!(
            crate::check::editor_result_fits(
                types,
                &draft.line().thing.identity(),
                "existence.opacity",
                &EditorScope::default(),
                &Type::Any,
                |_| crate::syntax::parse_value("existence.opacity", "put(none)").unwrap(),
            ),
            "an optional property still permits an authored absence expression"
        );
    });
}

#[test]
fn open_record_names_use_authored_result_fields_before_a_fresh_name() {
    let (editor, draft, context) = fixture();
    let context = Hole {
        ty: Type::Any,
        whole: false,
        result_hints: vec![Type::list(Type::record([
            ("title".into(), Type::Text),
            ("active".into(), Type::Boolean),
        ]))],
        ..context
    };
    let mut open = open_records::OpenRecord::new(context, Type::Any, false);
    open.apply(&Pick::AddItem).unwrap();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(
            !open.choices(types).iter().any(|choice| choice.pick == Pick::Name("title".into())),
            "outer result hints guide private witnesses; public field names keep their existing rule"
        );
        let mut proposed = Vec::new();
        assert!(open_records::complete(
            &draft,
            &open,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| {
                let Some(entries) = record_fields(&value) else { return false };
                proposed.push(entries.iter().map(|(name, _)| name.to_string()).collect::<Vec<_>>());
                true
            },
        ));
        assert_eq!(proposed, vec![vec!["title".to_string(), "active".to_string()]]);
    });
}

#[test]
fn record_name_probes_keep_existing_fields_and_real_map_keys() {
    let (editor, _, context) = fixture();
    crate::check::with_editor_context(editor.document(), |types| {
        let mut open = open_records::OpenRecord::new(
            Hole { hints: vec![Type::record([("title".into(), Type::Text)])], ..context.clone() },
            Type::Any,
            false,
        );
        open.apply(&Pick::AddItem).unwrap();
        open.apply(&Pick::Name("title".into())).unwrap();
        assert!(!open.choices(types).iter().any(|choice| choice.pick == Pick::Name("title".into())));
        assert!(open.apply(&Pick::Name("title".into())).is_err());
        let mut map = open_records::OpenRecord::new(context, Type::Number, true);
        map.apply(&Pick::AddItem).unwrap();
        map.apply(&Pick::Value(Value::text("a literal/key"))).unwrap();
        let Some(Node::Record { entries }) = map.value().as_node().cloned() else { panic!() };
        assert_eq!(entries[0].0.as_ref(), "a literal/key");
    });
}

#[test]
fn a_named_open_field_keeps_its_authored_enum_result_witness() {
    let (editor, draft, context) = fixture();
    let mut open = open_records::OpenRecord::new(
        Hole {
            ty: Type::Any,
            whole: false,
            result_hints: vec![Type::record([("kind".into(), Type::symbols(["page", "template"]))])],
            ..context
        },
        Type::Any,
        false,
    );
    open.apply(&Pick::AddItem).unwrap();
    open.apply(&Pick::Name("kind".into())).unwrap();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(open_records::complete(
            &draft,
            &open,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| {
                let Some(entries) = record_fields(&value) else { return false };
                entries.len() == 1
                    && entries[0].0.as_ref() == "kind"
                    && matches!(&entries[0].1, Value::Symbol(name) if name.as_ref() == "page")
            }
        ));
        assert!(
            matches!(open.value().as_node(), Some(Node::Record { entries }) if entries[0].1.as_node() == Some(&Node::Hole)),
            "the witness must not fill the authored draft"
        );
    });
}

fn record_fields(value: &Value) -> Option<Vec<(Rc<str>, Value)>> {
    match value {
        Value::Record(record) => {
            Some(record.iter().map(|(name, value)| (name.clone(), value.clone())).collect())
        }
        Value::Expr(node) => match &**node {
            Node::Record { entries } => Some(entries.clone()),
            _ => None,
        },
        _ => None,
    }
}

fn typed_record_argument() -> (Editor, ValueDraft, Hole) {
    let files = [
        ("package.dsn".into(), b"desen 1\n\npackage acme/shapes\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec()),
        ("pages/work.dsn".into(), b"page work\n\nthing host\n  state.local: { $width: length = 1 }\n\n  thing root\n    paint: { width: 2, color: #000000 }\n    structure.instance: card\n".to_vec()),
        ("templates/card.dsn".into(), b"thing card\n  structure.template: true\n  structure.parameters: { $paint: { width: length, color: color } }\n".to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:?}");
    let editor = Editor::new(&package.unwrap());
    let line = LineRef::new(
        &ThingRef { page: Page::new("work"), path: vec!["host".into(), "root".into()] },
        "paint",
    );
    let draft = editor.begin_value(&line).unwrap();
    let Part::Hole(context) = &draft.state.root else { panic!() };
    let context = context.clone();
    (editor, draft, context)
}

fn an_open_typed_record(context: Hole) -> open_records::OpenRecord {
    open_records::OpenRecord::new(
        Hole {
            ty: Type::Any,
            whole: false,
            result_hints: vec![Type::record([("width".into(), Type::Length), ("color".into(), Type::Color)])],
            ..context
        },
        Type::Any,
        false,
    )
}

#[test]
fn an_incompatible_authored_record_field_does_not_search_later_fields() {
    let (editor, mut draft, context) = typed_record_argument();
    let mut open = an_open_typed_record(context);
    open.apply(&Pick::AddItem).unwrap();
    open.apply(&Pick::Name("width".into())).unwrap();
    *open.expression_mut().unwrap() = Part::Value(Value::Boolean(true));
    let part = Part::OpenRecord(Box::new(open));
    Rc::make_mut(&mut draft.state).root = part.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        WITNESSES.with(|count| count.set(0));
        assert!(!completions(
            &draft,
            &part,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| locally_valid(&editor, &draft, &value)
        ));
        WITNESSES
            .with(|count| assert_eq!(count.get(), 1, "later values cannot make a boolean width a length"));
    });
}

#[test]
fn a_compatible_authored_record_field_can_complete_later_fields() {
    let (editor, mut draft, context) = typed_record_argument();
    let mut open = an_open_typed_record(context);
    open.apply(&Pick::AddItem).unwrap();
    open.apply(&Pick::Name("width".into())).unwrap();
    *open.expression_mut().unwrap() = Part::Value(Value::Length { px: 1.0, pct: 0.0 });
    let part = Part::OpenRecord(Box::new(open));
    Rc::make_mut(&mut draft.state).root = part.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(completions(
            &draft,
            &part,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| locally_valid(&editor, &draft, &value)
        ));
    });
}

#[test]
fn a_required_open_record_field_keeps_its_real_result_type() {
    let (editor, mut draft, context) = typed_record_argument();
    let mut open = an_open_typed_record(context);
    open.apply(&Pick::AddItem).unwrap();
    open.apply(&Pick::Name("width".into())).unwrap();
    Rc::make_mut(&mut draft.state).root = Part::OpenRecord(Box::new(open));
    let before = draft.state.root.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(result_fits(&draft, types, &EditorScope::default(), &Type::Length));
        assert!(!result_fits(&draft, types, &EditorScope::default(), &Type::Boolean));
    });
    assert_eq!(draft.state.root, before, "prefix fields remain private holes");
}

#[test]
fn a_closed_record_does_not_acquire_missing_required_fields() {
    let (editor, mut draft, context) = typed_record_argument();
    let mut open = an_open_typed_record(context);
    open.apply(&Pick::AddItem).unwrap();
    open.apply(&Pick::Name("width".into())).unwrap();
    *open.expression_mut().unwrap() = Part::Value(Value::Length { px: 1.0, pct: 0.0 });
    open.apply(&Pick::Finish).unwrap();
    Rc::make_mut(&mut draft.state).root = Part::OpenRecord(Box::new(open));
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(!result_fits(&draft, types, &EditorScope::default(), &Type::Any));
    });
}

#[test]
fn a_local_operator_probe_keeps_required_fields_of_its_open_record() {
    let (editor, mut draft, context) = typed_record_argument();
    let mut open = an_open_typed_record(context.clone());
    open.apply(&Pick::AddItem).unwrap();
    open.apply(&Pick::Name("width".into())).unwrap();
    let color = crate::syntax::parse_expr("#000000").unwrap();
    let fallback =
        record(vec![("width".into(), Value::Length { px: 1.0, pct: 0.0 }), ("color".into(), color.clone())]);
    Rc::make_mut(&mut draft.state).root = Part::Binary {
        operator: BinaryOp::Coalesce,
        left: Box::new(Part::Call {
            target: Callable::Function("first".into()),
            arguments: vec![Part::List {
                item: Hole { ty: Type::Any, ..context.clone() },
                items: vec![Part::OpenRecord(Box::new(open))],
                closed: true,
            }],
            closed: true,
            context: Hole { ty: Type::Any, ..context.clone() },
        }),
        right: Box::new(Part::Value(fallback.clone())),
        context,
    };
    let before = draft.state.root.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(result_fits(&draft, types, &EditorScope::default(), &Type::Length));
        assert!(!result_fits(&draft, types, &EditorScope::default(), &Type::Boolean));
    });
    assert_eq!(draft.state.root, before);
    let full_record =
        record(vec![("width".into(), expr(Node::Var { name: "width".into() })), ("color".into(), color)]);
    let final_value = expr(Node::Binary {
        operator: BinaryOp::Coalesce,
        left: expr(Node::Call { function: "first".into(), args: vec![Value::list(vec![full_record])] }),
        right: fallback,
    });
    assert!(locally_valid(&editor, &draft, &final_value), "the real source continuation must exist");
}

#[test]
fn required_typed_record_fields_remain_future_holes_in_a_result_probe() {
    let (editor, mut draft, context) = typed_record_argument();
    let Type::Record(fields) = context.ty.clone() else { panic!() };
    Rc::make_mut(&mut draft.state).root = Part::Record {
        fields,
        context: context.clone(),
        entries: vec![("width".into(), Part::Hole(Hole { ty: Type::Length, whole: false, ..context }))],
        closed: false,
    };
    let before = draft.state.root.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(result_fits(&draft, types, &EditorScope::default(), &Type::Length));
        assert!(!result_fits(&draft, types, &EditorScope::default(), &Type::Boolean));
    });
    assert_eq!(draft.state.root, before);
}

#[test]
fn an_unfinished_match_keeps_its_future_wildcard_arm_in_a_result_probe() {
    let (editor, mut draft, context) = fixture();
    let pattern = Part::Binary {
        operator: BinaryOp::Ne,
        left: Box::new(Part::Hole(Hole { ty: Type::Any, ..context.clone() })),
        right: Box::new(Part::Hole(Hole { ty: Type::Any, ..context.clone() })),
        context: Hole { ty: Type::Any, test: true, ..context.clone() },
    };
    Rc::make_mut(&mut draft.state).root = Part::Control(Box::new(control::Control::Match {
        subject: control::Subject::Guard,
        arms: vec![(pattern, Part::Hole(context.clone()))],
        context,
        closed: false,
    }));
    let before = draft.state.root.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(result_fits_with(&draft, types, &EditorScope::default(), &Type::Any, |_| hole()));
    });
    assert_eq!(draft.state.root, before);
    let Part::Control(control) = &mut Rc::make_mut(&mut draft.state).root else { panic!() };
    let control::Control::Match { closed, .. } = &mut **control else { panic!() };
    *closed = true;
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(!result_fits_with(&draft, types, &EditorScope::default(), &Type::Any, |_| hole()));
    });
    let value = crate::syntax::parse_value("existence.opacity", "match { 1 != 0: 0.5, _: 0.6 }").unwrap();
    assert!(locally_valid(&editor, &draft, &value));
}

#[test]
fn an_immutable_text_result_does_not_search_numeric_lambda_contents() {
    let (editor, mut draft, mut context) = fixture();
    context.ty = Type::Any;
    context.whole = false;
    crate::check::with_editor_context(editor.document(), |types| {
        let text = form_part(ValueForm::Text, &context, types).unwrap();
        Rc::make_mut(&mut draft.state).root = Part::Call {
            target: Callable::Function("sum".into()),
            arguments: vec![
                Part::Value(Value::list(vec![Value::Number(1.0)])),
                Part::Lambda {
                    parameters: vec![("element".into(), Type::Number)],
                    body: Box::new(text.clone()),
                },
            ],
            closed: true,
            context: context.clone(),
        };
        WITNESSES.with(|count| count.set(0));
        assert!(!completions(
            &draft,
            &text,
            types,
            &active_scope(&draft.state.root, &draft),
            &mut Search::default(),
            &mut |value| {
                let root = witness_part(&draft, &text, Part::Value(value));
                locally_valid(&editor, &draft, &root.value())
            }
        ));
        WITNESSES.with(|count| assert_eq!(count.get(), 1, "every interpolation still returns text"));
    });
}

#[test]
fn a_later_variadic_any_field_can_widen_an_existing_record_field() {
    let (editor, mut draft, mut context) = fixture();
    let local = crate::syntax::parse_value("state.local", "{ $data: map<any> = {} }").unwrap();
    let editor =
        editor.apply(&Command::Set(LineRef::new(&draft.line().thing, "state.local"), local)).unwrap();
    let proof = crate::syntax::parse_value(
        "state.derived",
        "{ $items: list<{ name: text }> = concat([{ name: 1 }], [{ name: $data.unknown }]) }",
    )
    .unwrap();
    let output =
        editor.apply(&Command::Set(LineRef::new(&draft.line().thing, "state.derived"), proof)).unwrap();
    assert!(output.errors().is_empty(), "future authored any can widen the generic result");
    context.ty = Type::Any;
    context.whole = false;
    crate::check::with_editor_context(editor.document(), |types| {
        let text = form_part(ValueForm::Text, &context, types).unwrap();
        let list = Part::List { item: context.clone(), items: vec![text.clone()], closed: true };
        Rc::make_mut(&mut draft.state).root = Part::Call {
            target: Callable::Function("concat".into()),
            arguments: vec![list],
            closed: false,
            context: context.clone(),
        };
        assert!(
            completions(&draft, &text, types, &EditorScope::default(), &mut Search::default(), &mut |_| true),
            "an open generic parent remains undecided"
        );
    });
}

#[test]
fn a_text_template_keeps_its_future_literal_date_normalization() {
    let (editor, draft, mut context) = fixture();
    let mut draft = editor.begin_value(&LineRef::new(&draft.line().thing, "state.derived")).unwrap();
    context.ty = Type::Text;
    context.whole = false;
    context.constant = false;
    context.input_formats = vec![crate::value::TextFormat::IsoTime];
    crate::check::with_editor_context(editor.document(), |types| {
        for pick in [
            Pick::Form(ValueForm::Declarations),
            Pick::AddItem,
            Pick::Name("when".into()),
            Pick::Value(expr(Node::TBuiltin { name: "time".into(), args: Vec::new() })),
        ] {
            let previous = draft.clone();
            apply_pick(&mut Rc::make_mut(&mut draft.state).root, &pick, types, &previous).unwrap();
        }
        let text = form_part(ValueForm::Text, &context, types).unwrap();
        let Part::Declarations(declarations) = &mut Rc::make_mut(&mut draft.state).root else { panic!() };
        *declarations.expression_mut().unwrap() = Part::Call {
            target: Callable::Function("time".into()),
            arguments: vec![text.clone()],
            closed: false,
            context: Hole { ty: Type::Time, ..context.clone() },
        };
        assert!(
            completions(
                &draft,
                &text,
                types,
                &active_scope(&draft.state.root, &draft),
                &mut Search::default(),
                &mut |value| {
                    let root = witness_part(&draft, &text, Part::Value(value));
                    locally_valid(&editor, &draft, &crate::syntax::normal::normalize_value(&root.value()))
                }
            ),
            "future literal parts normalize to text and permit a real present time result"
        );
    });
}

#[test]
fn an_interpolation_conditional_does_not_search_after_an_immutable_quote() {
    let (editor, mut draft) = text_call_prefix(false);
    let Part::Text { context, .. } = &draft.state.root else { panic!() };
    let mut context = context.clone();
    context.ty = Type::Text;
    context.constant = true;
    context.whole = false;
    let conditional = Part::Conditional {
        condition: Box::new(Part::Value(Value::Boolean(true))),
        then: Box::new(Part::Hole(context.clone())),
        otherwise: Box::new(Part::Hole(context.clone())),
    };
    Rc::make_mut(&mut draft.state).root = Part::Text {
        item: context.clone(),
        items: vec![Part::Value(Value::Text("pages/".into())), conditional.clone()],
        closed: true,
        context,
    };
    crate::check::with_editor_context(editor.document(), |types| {
        WITNESSES.with(|count| count.set(0));
        assert!(!completions(
            &draft,
            &conditional,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |_| false,
        ));
        WITNESSES.with(|count| assert_eq!(count.get(), 3, "the else branch cannot remove the quote"));
    });
}

#[test]
fn a_conditional_outside_interpolation_keeps_literal_text_branches() {
    let (editor, draft) = text_call_prefix(false);
    let mut draft = editor.begin_value(draft.line()).unwrap();
    let Part::Hole(context) = &draft.state.root else { panic!() };
    let context = Hole { ty: Type::Text, whole: false, ..context.clone() };
    Rc::make_mut(&mut draft.state).root = Part::Conditional {
        condition: Box::new(Part::Value(Value::Boolean(true))),
        then: Box::new(Part::Hole(context.clone())),
        otherwise: Box::new(Part::Hole(context)),
    };
    let before = draft.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(completions(
            &draft,
            &draft.state.root,
            types,
            &initial_scope(&draft),
            &mut Search::default(),
            &mut |value| locally_valid(&editor, &draft, &value),
        ));
    });
    assert_eq!(draft, before);
}

#[test]
fn a_completed_nested_call_reuses_its_actual_value_once() {
    let (editor, draft, context) = fixture();
    let inner = Part::Call {
        target: Callable::Function("abs".into()),
        arguments: vec![Part::Value(Value::Number(-1.0))],
        closed: true,
        context: context.clone(),
    };
    let part = Part::Call {
        target: Callable::Function("abs".into()),
        arguments: vec![inner],
        closed: true,
        context,
    };
    let value = part.value();
    let before = draft.clone();
    crate::check::with_editor_context(editor.document(), |types| {
        WITNESSES.with(|count| count.set(0));
        assert!(completions(
            &draft,
            &part,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |actual| actual == value
        ));
        WITNESSES.with(|count| assert_eq!(count.get(), 1, "closed operands must not be searched again"));
    });
    assert_eq!(draft, before);
}

#[test]
fn a_completed_call_still_requires_the_current_checker_context() {
    let (editor, draft, mut context) = fixture();
    context.ty = Type::Text;
    let part = Part::Call {
        target: Callable::Function("abs".into()),
        arguments: vec![Part::Value(Value::Number(-1.0))],
        closed: true,
        context,
    };
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(!completions(
            &draft,
            &part,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |_| true
        ));
    });
}

#[test]
fn an_open_call_keeps_searching_its_unwritten_arguments() {
    let (editor, draft, context) = fixture();
    let part = Part::Call {
        target: Callable::Function("abs".into()),
        arguments: Vec::new(),
        closed: false,
        context,
    };
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(completions(
            &draft,
            &part,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |value| matches!(value.as_node(), Some(Node::Call { args, .. }) if args.len() == 1)
        ));
    });
}

#[test]
fn later_generic_arguments_can_join_the_authored_prefix_type() {
    let (editor, draft, mut context) = fixture();
    context.ty = Type::Any;
    context.whole = false;
    let first = Value::list(vec![record([("title".into(), Value::Text("row".into()))])]);
    let second = Value::list(vec![Value::Number(1.0)]);
    let target = Callable::Function("concat".into());
    let whole = target.value(vec![first.clone(), second.clone()]);
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(
            expression_valid(&draft, types, &whole, &context, &EditorScope::default()),
            "the real signature solver accepts the generic join"
        );
        let params = parameters(&draft, types, &EditorScope::default(), &target, &[first]);
        let next = argument_hole(&params, &context).unwrap();
        assert!(
            expression_valid(&draft, types, &second, &next, &EditorScope::default()),
            "the next argument cannot be restricted to the prefix's record type"
        );
    });
}

#[test]
fn a_later_numeric_argument_can_widen_number_to_an_angle() {
    let (editor, draft, mut context) = fixture();
    context.ty = Type::Any;
    context.whole = false;
    let target = Callable::Function("min".into());
    let first = Value::Number(5.0);
    let second = Value::Angle(10.0);
    let whole = target.value(vec![first.clone(), second.clone()]);
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(expression_valid(&draft, types, &whole, &context, &EditorScope::default()));
        let params = parameters(&draft, types, &EditorScope::default(), &target, &[first]);
        let next = argument_hole(&params, &context).unwrap();
        assert!(
            expression_valid(&draft, types, &second, &next, &EditorScope::default()),
            "N's current number binding can become an angle"
        );
    });
}

#[test]
fn a_numeric_m_parameter_keeps_its_bound_duration_domain() {
    let (editor, draft, mut context) = fixture();
    context.ty = Type::Any;
    context.whole = false;
    let target = Callable::Function("mod".into());
    crate::check::with_editor_context(editor.document(), |types| {
        let params = parameters(&draft, types, &EditorScope::default(), &target, &[Value::Duration(2000.0)]);
        let next = argument_hole(&params, &context).unwrap();
        assert!(expression_valid(&draft, types, &Value::Duration(1000.0), &next, &EditorScope::default()));
        assert!(!expression_valid(&draft, types, &Value::Angle(10.0), &next, &EditorScope::default()));
        assert!(!expression_valid(&draft, types, &Value::Number(1.0), &next, &EditorScope::default()));
    });
}

#[test]
fn a_closed_call_cannot_witness_missing_required_arguments() {
    let (editor, draft, mut context) = fixture();
    context.ty = Type::Text;
    let part = Part::Call {
        target: Callable::Function("trim".into()),
        arguments: Vec::new(),
        closed: true,
        context,
    };
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(!completions(
            &draft,
            &part,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |_| true,
        ));
    });
}

#[test]
fn a_closed_call_can_omit_optional_signature_arguments() {
    let (editor, draft, context) = fixture();
    let part = Part::Call {
        target: Callable::Function("round".into()),
        arguments: vec![Part::Value(Value::Number(1.5))],
        closed: true,
        context,
    };
    crate::check::with_editor_context(editor.document(), |types| {
        assert!(completions(
            &draft,
            &part,
            types,
            &EditorScope::default(),
            &mut Search::default(),
            &mut |_| true,
        ));
    });
}

#[test]
fn a_finite_record_witness_precedes_capability_navigation() {
    let (editor, draft, _) = typed_record_argument();
    crate::check::with_editor_context(editor.document(), |types| {
        WITNESSES.with(|count| count.set(0));
        let before = crate::syntax::format_package(editor.document());
        assert!(completions(
            &draft,
            &draft.state.root,
            types,
            &initial_scope(&draft),
            &mut Search::default(),
            &mut |value| {
                // This continuation accepts only a record AST. A same-typed
                // read is not a witness for the requested syntax.
                record_fields(&value).is_some() && editor.offered(&Command::Set(draft.line().clone(), value))
            },
        ));
        assert_eq!(crate::syntax::format_package(editor.document()), before);
        WITNESSES.with(|count| {
            assert!(
                count.get() <= 4,
                "the hole, record and its two fields need four grammar visits, got {}",
                count.get()
            );
        });
    });
}
