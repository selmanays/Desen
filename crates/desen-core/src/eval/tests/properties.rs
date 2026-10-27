//! Laws of equality, ordering, conversion and number writing, checked on
//! generated values (spec 05 §3.8, §7, §11).

use std::cmp::Ordering;

use super::*;
use crate::eval::ops::{equal, order};
use crate::eval::{convert, fits, positional, zero};
use crate::syntax::node::BinaryOp;
use crate::types::zero_value;
use crate::value::Color;

struct Gen(SplitMix64);

#[test]
fn scalar_equality_keeps_node_cost_without_a_work_stack() {
    let expression = crate::syntax::parse_expr("1 + 2").unwrap();
    let pairs = [
        (Value::None, Value::None, true),
        (num(3.0), Value::Angle(3.0), true),
        (Value::Angle(3.0), num(3.0), true),
        (num(3.0), Value::Angle(4.0), false),
        (text("same"), text("same"), true),
        (text("left"), text("right"), false),
        (expression.clone(), expression, true),
        (Value::None, Value::list(vec![num(1.0)]), false),
        (record(&[("x", num(1.0))]), num(1.0), false),
    ];
    crate::eval::ops::EQUALITY_STACK_HEAP.with(|n| n.set(0));
    for _ in 0..64 {
        for (a, b, expected) in &pairs {
            let mut count = 7;
            assert_eq!(crate::eval::ops::equal_counting(a, b, &mut count), *expected);
            assert_eq!(count, 8);
        }
    }
    let heaps = crate::eval::ops::EQUALITY_STACK_HEAP.with(std::cell::Cell::get);
    let shared = record(&[("items", Value::list(vec![num(1.0), num(2.0)])), ("empty", Value::None)]);
    let mut count = 0;
    assert!(crate::eval::ops::equal_counting(&shared, &shared, &mut count));
    assert_eq!(count, 5, "shared aggregates still visit every compared value node");
    assert_eq!(heaps, 0, "scalar and cross-kind equality needs no work stack");
}

#[test]
fn single_members_keep_reads_and_steps_without_a_name_vector() {
    let mut env = FakeEnv::new().var("r", record(&[("value", num(9.0))])).var("absent", Value::None);
    let member = crate::syntax::parse_expr("$r.value").unwrap();
    let mut locals = Locals::new();
    crate::eval::expr::MEMBER_CHAIN_HEAP.with(|n| n.set(0));
    for _ in 0..512 {
        let before = env.steps;
        assert_eq!(evaluate(&member, &mut locals, &mut env).unwrap(), num(9.0));
        assert_eq!(env.steps, before + 2);
    }
    assert_eq!(run_in(&mut env, "$absent.value").unwrap(), Value::None);
    assert_eq!(run_in(&mut env, "@root.parent").unwrap(), Value::None);
    env.vars.insert("detached".into(), Value::Thing(ThingRef { index: 99, generation: 0 }));
    assert_eq!(run_in(&mut env, "$detached.parent").unwrap_err().code, "R7011");
    let heaps = crate::eval::expr::MEMBER_CHAIN_HEAP.with(std::cell::Cell::get);
    env.vars.insert("nested".into(), record(&[("leaf", record(&[("value", num(9.0))]))]));
    let before = env.steps;
    assert_eq!(run_in(&mut env, "$nested.leaf.value").unwrap(), num(9.0));
    assert_eq!(env.steps, before + 3);
    assert_eq!(crate::eval::expr::MEMBER_CHAIN_HEAP.with(std::cell::Cell::get), heaps + 1);
    env.budget = env.steps + 1;
    assert_eq!(evaluate(&member, &mut locals, &mut env).unwrap_err().code, "R7201");
    assert_eq!(heaps, 0, "single members borrow their existing name");
}

impl Gen {
    fn below(&mut self, n: u64) -> u64 {
        self.0.next_u64() % n
    }

    fn number(&mut self) -> f64 {
        match self.below(4) {
            0 => self.below(10) as f64,
            1 => (self.below(2001) as f64 - 1000.0) / 8.0,
            2 => f64::from_bits(self.0.next_u64() >> 2) * if self.below(2) == 0 { 1.0 } else { -1.0 },
            _ => (self.below(1 << 20) as f64) * 1e-9,
        }
    }

    fn name(&mut self) -> String {
        ["a", "b", "x-1", "sm", "md", "top-left"][self.below(6) as usize].to_string()
    }

    fn scalar(&mut self) -> Value {
        match self.below(11) {
            0 => Value::None,
            1 => Value::Boolean(self.below(2) == 0),
            2 => Value::Number(self.number() + 0.0),
            3 => Value::length(self.number(), self.number()).unwrap_or(Value::None),
            4 => Value::Duration(self.number() + 0.0),
            5 => Value::Angle(self.number() + 0.0),
            6 => Value::Color(Color { r: self.below(256) as u8, g: 0, b: self.below(256) as u8, a: 255 }),
            7 => Value::text(["", "a", "é", "a b", "\u{1F600}"][self.below(5) as usize]),
            8 => Value::symbol(&self.name()),
            9 => Value::path("geometry.size"),
            _ => Value::Time(self.below(1 << 40) as f64),
        }
    }

    fn value(&mut self, depth: u32) -> Value {
        if depth == 0 {
            return self.scalar();
        }
        match self.below(4) {
            0 => {
                let n = self.below(4);
                Value::list((0..n).map(|_| self.value(depth - 1)).collect())
            }
            1 => {
                let n = self.below(4);
                Value::record(
                    (0..n).map(|_| (Rc::from(self.name().as_str()), self.value(depth - 1))).collect(),
                )
            }
            _ => self.scalar(),
        }
    }

    /// A value shaped after `ty`, with a random wrong part now and then.
    fn value_for(&mut self, ty: &Type) -> Value {
        if self.below(8) == 0 {
            return self.scalar();
        }
        match ty {
            Type::Boolean => Value::Boolean(true),
            Type::Number | Type::Angle | Type::Length => Value::Number(self.number() + 0.0),
            Type::Duration => Value::Duration(1.0),
            Type::Text => Value::text("t"),
            Type::Color => Value::Color(Color { r: 1, g: 2, b: 3, a: 4 }),
            Type::Symbol | Type::Symbols(_) => Value::symbol(["a", "sm", "zz"][self.below(3) as usize]),
            Type::Time => Value::Time(0.0),
            Type::Optional(inner) => {
                if self.below(3) == 0 {
                    Value::None
                } else {
                    self.value_for(inner)
                }
            }
            Type::List(inner) | Type::Map(inner) => {
                let items: Vec<Value> = (0..self.below(3)).map(|_| self.value_for(inner)).collect();
                if matches!(ty, Type::List(_)) {
                    Value::list(items)
                } else {
                    Value::record(
                        items
                            .into_iter()
                            .enumerate()
                            .map(|(i, v)| (Rc::from(format!("k{i}").as_str()), v))
                            .collect(),
                    )
                }
            }
            Type::Record(fields) => {
                let mut entries: Vec<(Rc<str>, Value)> = Vec::new();
                for field in fields.iter() {
                    if self.below(5) != 0 {
                        let value = self.value_for(&field.ty);
                        entries.push((field.name.clone(), value));
                    }
                }
                if self.below(3) == 0 {
                    entries.push(("extra".into(), self.scalar()));
                }
                Value::record(entries.into_iter().collect())
            }
            _ => self.value(2),
        }
    }

    fn ty(&mut self, depth: u32) -> Type {
        let simple = [
            Type::Any,
            Type::Boolean,
            Type::Number,
            Type::Length,
            Type::Angle,
            Type::Duration,
            Type::Text,
            Type::Color,
            Type::Symbol,
            Type::Time,
            Type::symbols(["a", "sm"]),
            Type::optional(Type::Number),
        ];
        if depth == 0 {
            return simple[self.below(simple.len() as u64) as usize].clone();
        }
        match self.below(5) {
            0 => Type::list(self.ty(depth - 1)),
            1 => Type::map(self.ty(depth - 1)),
            2 => Type::record([
                ("a".into(), self.ty(depth - 1)),
                ("b".into(), Type::optional(self.ty(depth - 1))),
            ]),
            3 => Type::optional(self.ty(depth - 1)),
            _ => simple[self.below(simple.len() as u64) as usize].clone(),
        }
    }
}

fn shuffled_record(g: &mut Gen, value: &Value) -> Value {
    match value {
        Value::Record(record) => {
            let mut entries: Vec<(Rc<str>, Value)> =
                record.iter().map(|(k, v)| (k.clone(), shuffled_record(g, v))).collect();
            for i in (1..entries.len()).rev() {
                entries.swap(i, g.below(i as u64 + 1) as usize);
            }
            Value::record(entries.into_iter().collect())
        }
        Value::List(items) => Value::list(items.iter().map(|item| shuffled_record(g, item)).collect()),
        other => other.clone(),
    }
}

#[test]
fn equality_is_an_equivalence_that_ignores_key_order() {
    let mut g = Gen(SplitMix64::new(1));
    for _ in 0..2000 {
        let a = g.value(3);
        let b = g.value(3);
        assert!(equal(&a, &a));
        assert_eq!(equal(&a, &b), equal(&b, &a));
        // Value's own equality keeps kinds apart; `==` widens numbers.
        if a == b {
            assert!(equal(&a, &b));
        }
        let shuffled = shuffled_record(&mut g, &a);
        assert!(equal(&a, &shuffled), "{a:?} vs {shuffled:?}");
    }
}

#[test]
fn ordering_is_antisymmetric_where_defined() {
    let mut g = Gen(SplitMix64::new(2));
    for _ in 0..5000 {
        let (a, b) = (g.scalar(), g.scalar());
        if let (Ok(x), Ok(y)) = (order(&a, &b), order(&b, &a)) {
            assert_eq!(x, y.reverse(), "{a:?} {b:?}");
            if x == Ordering::Equal {
                assert!(equal(&a, &b), "{a:?} {b:?}");
            }
        }
    }
}

#[test]
fn conversion_is_idempotent_and_agrees_with_fits() {
    let mut g = Gen(SplitMix64::new(3));
    let types = Types::new();
    let mut converted = 0;
    for _ in 0..5000 {
        let ty = g.ty(2);
        let value = if g.below(4) == 0 { g.value(2) } else { g.value_for(&ty) };
        assert_eq!(convert(value.clone(), &Type::Any, &types).ok(), Some(value.clone()));
        if fits(&value, &ty, &types) {
            assert!(convert(value.clone(), &ty, &types).is_ok(), "{value:?} fits {ty} but does not convert");
        }
        if let Ok(once) = convert(value.clone(), &ty, &types) {
            converted += 1;
            assert!(fits(&once, &ty, &types), "{once:?} does not fit {ty}");
            assert_eq!(convert(once.clone(), &ty, &types).ok(), Some(once.clone()), "{ty}");
        }
    }
    assert!(converted > 500);
}

#[test]
fn zero_values_fit_their_types() {
    let mut g = Gen(SplitMix64::new(4));
    let types = Types::new();
    for _ in 0..2000 {
        let ty = g.ty(3);
        if let Some(z) = zero_value(&ty, &types) {
            let value = zero(&z);
            assert!(fits(&value, &ty, &types), "{value:?} is not a {ty}");
        }
    }
}

#[test]
fn records_project_onto_their_type() {
    let types = Types::new();
    let ty = Type::record([("x".into(), Type::Angle), ("tag".into(), Type::optional(Type::Text))]);
    let value = record(&[("extra", num(1.0)), ("x", num(90.0))]);
    let converted = convert(value.clone(), &ty, &types).unwrap();
    assert_eq!(converted, record(&[("x", Value::Angle(90.0)), ("tag", Value::None)]));
    assert!(!fits(&value, &ty, &types));
    assert!(fits(&converted, &ty, &types));
    let missing = record(&[("tag", text("t"))]);
    assert_eq!(convert(missing, &ty, &types).unwrap_err().code, "R7006");
    assert_eq!(convert(num(0.0), &Type::Duration, &types).unwrap(), Value::Duration(0.0));
    assert!(convert(num(1.0), &Type::Duration, &types).is_err());
    assert!(convert(text("sm"), &Type::symbols(["sm"]), &types).is_err());
    assert!(convert(sym("sm"), &Type::symbols(["sm"]), &types).is_ok());
    let union = Type::union([Type::Text, Type::Length, Type::symbols(["auto"])]).unwrap();
    assert!(convert(sym("auto"), &union, &types).is_ok());
    assert!(convert(num(3.0), &union, &types).is_ok());
    assert!(convert(sym("fit"), &union, &types).is_err());
    let named = Type::Named(crate::types::TypeName::engine("Point"));
    assert_eq!(
        convert(record(&[("y", num(2.0)), ("x", num(1.0)), ("z", num(0.0))]), &named, &types).unwrap(),
        point(1.0, 2.0)
    );
}

#[test]
fn named_optional_record_fields_fit_convert_and_preserve_required_fields() {
    let types = Types::new().with("Maybe", Type::optional(Type::Text));
    let maybe = Type::Named(TypeName::local("Maybe"));
    let ty = Type::record([("title".into(), Type::Text), ("note".into(), maybe)]);
    let value = record(&[("title", text("Chosen"))]);
    assert!(fits(&value, &ty, &types), "a named optional field may be absent at runtime");
    let converted = convert(value, &ty, &types).unwrap();
    assert_eq!(converted, record(&[("title", text("Chosen")), ("note", Value::None)]));
    assert!(fits(&converted, &ty, &types));
    assert_eq!(convert(converted.clone(), &ty, &types).unwrap(), converted);
    let source = Type::record([("title".into(), Type::Text)]);
    assert!(crate::types::assignable(&source, &ty, &types));
    assert!(!crate::types::equivalent(&source, &ty, &types));
    assert_eq!(convert(record(&[]), &ty, &types).unwrap_err().code, "R7006");
    assert!(!fits(&record(&[]), &ty, &types));
    assert!(fits(&zero(&zero_value(&ty, &types).unwrap()), &ty, &types));
}

#[test]
fn unchanged_nested_conversions_keep_identity_after_validating_every_element() {
    let types = Types::new();
    let expression = crate::syntax::parse_expr("1 + 2").unwrap();
    let leaf = record(&[("x", Value::Angle(90.0)), ("tag", Value::None), ("formula", expression.clone())]);
    let leaf_type = Type::record([
        ("x".into(), Type::Angle),
        ("tag".into(), Type::optional(Type::Text)),
        ("formula".into(), Type::Expr),
    ]);
    let map = record(&[("first", leaf.clone())]);
    let map_type = Type::Map(Box::new(leaf_type.clone()));
    let list = Value::list(vec![map.clone()]);
    let list_type = Type::List(Box::new(map_type.clone()));
    let outer = record(&[("items", list.clone())]);
    let outer_type = Type::record([("items".into(), list_type.clone())]);
    for (input, ty) in [(&leaf, &leaf_type), (&map, &map_type), (&list, &list_type), (&outer, &outer_type)] {
        let converted = convert(input.clone(), ty, &types).unwrap();
        let identical = match (input, &converted) {
            (Value::Record(a), Value::Record(b)) => Rc::ptr_eq(a, b),
            (Value::List(a), Value::List(b)) => crate::value::List::ptr_eq(a, b),
            _ => false,
        };
        assert!(identical, "a fully validated unchanged aggregate keeps its identity");
    }

    for changed in [
        record(&[("tag", Value::None), ("x", Value::Angle(90.0)), ("formula", expression.clone())]),
        record(&[
            ("x", Value::Angle(90.0)),
            ("tag", Value::None),
            ("formula", expression.clone()),
            ("extra", num(1.0)),
        ]),
        record(&[("x", Value::Angle(90.0)), ("formula", expression.clone())]),
        record(&[("x", num(90.0)), ("tag", Value::None), ("formula", expression.clone())]),
    ] {
        let converted = convert(changed.clone(), &leaf_type, &types).unwrap();
        let (Value::Record(before), Value::Record(after)) = (&changed, &converted) else { panic!("records") };
        assert!(!Rc::ptr_eq(before, after), "projection or coercion produces its converted representation");
        assert_eq!(after.iter().map(|(name, _)| name.as_ref()).collect::<Vec<_>>(), ["x", "tag", "formula"]);
        assert_eq!(converted, leaf);
        assert_eq!(after.get("x"), Some(&Value::Angle(90.0)));
        let (Some(Value::Expr(before)), Some(Value::Expr(after))) =
            (before.get("formula"), after.get("formula"))
        else {
            panic!("expression values")
        };
        assert!(crate::value::Expr::ptr_eq(before, after));
    }
    let changed_list = Value::list(vec![num(90.0)]);
    let converted = convert(changed_list.clone(), &Type::List(Box::new(Type::Angle)), &types).unwrap();
    assert_eq!(converted, Value::list(vec![Value::Angle(90.0)]));
    let (Value::List(before), Value::List(after)) = (&changed_list, &converted) else { panic!("lists") };
    assert!(!crate::value::List::ptr_eq(before, after));
    let invalid_list = Value::list(vec![map.clone(), record(&[("second", num(1.0))])]);
    assert_eq!(convert(invalid_list, &list_type, &types).unwrap_err().code, "R7006");
}

#[test]
fn numbers_are_written_so_they_read_back() {
    let mut g = Gen(SplitMix64::new(5));
    for _ in 0..5000 {
        let x = g.number() + 0.0;
        let written = positional(x);
        assert!(!written.contains('e'), "{written}");
        assert_eq!(written.parse::<f64>().ok(), Some(x), "{written}");
    }
}

#[test]
fn addition_of_numbers_commutes_and_subtraction_cancels() {
    let mut g = Gen(SplitMix64::new(6));
    for _ in 0..5000 {
        let (a, b) = (Value::Number(g.number() + 0.0), Value::Number(g.number() + 0.0));
        let ab = crate::eval::ops::arithmetic(BinaryOp::Add, &a, &b);
        let ba = crate::eval::ops::arithmetic(BinaryOp::Add, &b, &a);
        assert_eq!(ab.ok(), ba.ok());
        if let Ok(zero) = crate::eval::ops::arithmetic(BinaryOp::Sub, &a, &a) {
            assert!(matches!(zero, Value::Number(z) if z == 0.0 && z.is_sign_positive()));
        }
    }
}

#[test]
fn random_expressions_never_panic() {
    let mut g = Gen(SplitMix64::new(8));
    let atoms = [
        "1", "0", "-2.5", "50%", "1s", "90deg", "\"t\"", "none", "true", "sm", "[1, 2]", "{ a: 1 }", "$x",
        "$l", "#FF0000",
    ];
    let ops = ["+", "-", "*", "/", "==", "<", "in", "and", "??"];
    let functions =
        ["count", "first", "abs", "trim", "keys", "reverse", "floor", "sum", "format-json", "get"];
    for _ in 0..3000 {
        let a = atoms[g.below(atoms.len() as u64) as usize];
        let b = atoms[g.below(atoms.len() as u64) as usize];
        let op = ops[g.below(ops.len() as u64) as usize];
        let f = functions[g.below(functions.len() as u64) as usize];
        let source = match g.below(3) {
            0 => format!("{a} {op} {b}"),
            1 => format!("{f}({a})"),
            _ => format!("{f}({a}, {b})"),
        };
        let Ok(value) = crate::syntax::parse_expr(&source) else { continue };
        let mut env = FakeEnv::new().var("x", Value::None).var("l", list(vec![num(1.0), text("a")]));
        let _ = evaluate(&value, &mut Locals::new(), &mut env);
    }
}

#[test]
fn the_deepest_parsed_expressions_fit_a_small_stack() {
    // The parser keeps values within 128 levels; evaluating the deepest
    // shapes must fit well inside a 1 MiB stack (the web shell's).
    let sums = (0..60).fold("1".to_string(), |inner, _| format!("abs({inner} + 1)"));
    let lambdas = (0..40).fold("1".to_string(), |inner, i| format!("sum(map([1], $x{i} -> {inner}))"));
    for source in [&sums, &lambdas] {
        assert!(crate::syntax::parse_expr(source).is_ok(), "{source}");
    }
    let handle = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || (run(&sums).ok() == Some(num(61.0)), run(&lambdas).ok() == Some(num(1.0))))
        .unwrap();
    assert_eq!(handle.join().unwrap(), (true, true));
}

#[test]
fn repeated_lambdas_reuse_local_storage_and_small_call_arguments() {
    let mut env = FakeEnv::new();
    let mut locals = Locals::new();
    locals.bind("outer".into(), num(7.0));
    let depth = locals.depth();
    let source = crate::syntax::parse_expr("map(range(0, 512), $v -> abs($v - $outer))").unwrap();
    crate::eval::env::LOCAL_STORAGE_GROWS.with(|n| n.set(0));
    crate::eval::expr::CALL_ARGS_HEAP.with(|n| n.set(0));
    let result = evaluate(&source, &mut locals, &mut env).unwrap();
    let Value::List(items) = result else { panic!("a mapped list") };
    assert_eq!(items.len(), 512);
    for (i, value) in items.iter().enumerate() {
        assert_eq!(*value, num((i as f64 - 7.0).abs()));
    }
    assert_eq!(locals.depth(), depth);
    assert_eq!(locals.get("outer"), Some(&num(7.0)));
    assert!(locals.get("v").is_none());
    let storage = crate::eval::env::LOCAL_STORAGE_GROWS.with(std::cell::Cell::get);
    let arguments = crate::eval::expr::CALL_ARGS_HEAP.with(std::cell::Cell::get);
    assert!(storage <= 2 && arguments == 0, "lambda storage growths {storage}, argument heaps {arguments}");

    let nested = crate::syntax::parse_expr("map([1, 2], $a -> map([3, 4], $b -> $a + $b + $outer))").unwrap();
    assert_eq!(
        evaluate(&nested, &mut locals, &mut env).unwrap(),
        Value::list(vec![Value::list(vec![num(11.0), num(12.0)]), Value::list(vec![num(12.0), num(13.0)]),])
    );
    let failed = crate::syntax::parse_expr("map([1, 2], $a -> map([0], $b -> $a / $b))").unwrap();
    assert!(evaluate(&failed, &mut locals, &mut env).is_err());
    assert_eq!(locals.depth(), depth);
    assert_eq!(locals.get("outer"), Some(&num(7.0)));
    assert!(locals.get("a").is_none() && locals.get("b").is_none());
    let large = crate::syntax::parse_expr("concat([1], [2], [3], [4], [5])").unwrap();
    assert_eq!(
        evaluate(&large, &mut locals, &mut env).unwrap(),
        Value::list((1..=5).map(|n| num(f64::from(n))).collect())
    );
    assert_eq!(crate::eval::expr::CALL_ARGS_HEAP.with(std::cell::Cell::get), 1);
    for source in ["abs(1 / 0, uid())", "concat(1 / 0, uid(), none, none, none)"] {
        let before = env.steps;
        let rng = env.rng;
        let failed = crate::syntax::parse_expr(source).unwrap();
        assert!(evaluate(&failed, &mut locals, &mut env).is_err());
        assert_eq!(env.steps, before + 2);
        assert_eq!(env.rng, rng);
        assert_eq!(locals.depth(), depth);
    }
    locals.push_frame();
    locals.bind("outer".into(), num(20.0));
    assert_eq!(locals.get("outer"), Some(&num(20.0)));
    let mut clone = locals.clone();
    clone.pop_frame();
    assert_eq!(clone.get("outer"), Some(&num(7.0)));
    assert_eq!(locals.get("outer"), Some(&num(20.0)));
    locals.truncate(0);
    assert!(locals.get("outer").is_none());
}
