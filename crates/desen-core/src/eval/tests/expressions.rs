//! Operators, names, member access, indexing, `match` and interpolation
//! (spec 05 §6–§13).

use super::*;
use crate::eval::{select_match_arm, truthy_test};
use crate::value::{Color, FileRef};

fn length(px: f64, pct: f64) -> Value {
    Value::Length { px, pct }
}

#[test]
fn arithmetic_on_numbers_widens_and_never_gives_negative_zero() {
    assert_eq!(ok("1 + 2 * 3"), num(7.0));
    assert_eq!(ok("7 / 2"), num(3.5));
    let zero = ok("0 * -1");
    assert!(matches!(zero, Value::Number(x) if x == 0.0 && x.is_sign_positive()));
    assert!(matches!(ok("-(0)"), Value::Number(x) if x.is_sign_positive()));
    // A number next to a length is px; next to an angle it is degrees.
    assert_eq!(ok("50% + 10"), length(10.0, 50.0));
    assert_eq!(ok("100% - 16 - 4"), length(-20.0, 100.0));
    assert_eq!(ok("10deg + 5"), Value::Angle(15.0));
    assert_eq!(ok("2s + 500ms"), Value::Duration(2500.0));
    assert_eq!(ok("1fr + 2fr"), Value::Flex(3.0));
    assert_eq!(ok("2 * 1fr"), Value::Flex(2.0));
    assert_eq!(ok("(50% + 10) * 2"), length(20.0, 100.0));
    assert_eq!(ok("-(50% + 10)"), length(-10.0, -50.0));
    // A length whose % part cancels is a plain number.
    assert_eq!(ok("50% + 4 - 50%"), num(4.0));
    assert_eq!(ok("[1] + [2, 3]"), list(vec![num(1.0), num(2.0), num(3.0)]));
}

#[test]
fn division_follows_the_kind_rules() {
    assert_eq!(ok("10deg / 2"), Value::Angle(5.0));
    assert_eq!(ok("10deg / 5deg"), num(2.0));
    assert_eq!(ok("3s / 1500ms"), num(2.0));
    assert_eq!(ok("50% / 25%"), num(2.0));
    assert_eq!(ok("(100% - 0) / 2"), length(0.0, 50.0));
    assert_eq!(ok("0 / 50%"), num(0.0));
    assert_eq!(code("1 / 0"), "R7004");
    assert_eq!(code("10deg / 0"), "R7004");
    assert_eq!(code("50% / 0"), "R7004");
    assert_eq!(ok("(50% + 1) / 10"), length(0.1, 5.0));
    assert_eq!(code("(50% + 1) / 50%"), "R7004");
    let mut env = FakeEnv::new().var("big", num(1e308));
    assert_eq!(run_in(&mut env, "$big * 10").unwrap_err().code, "R7004");
    assert_eq!(code("\"a\" + 1"), "R7006");
    assert_eq!(code("1s + 1"), "R7006");
}

#[test]
fn equality_is_deep_and_counts_compared_nodes() {
    assert_eq!(ok("[1, [2, 3]] == [1, [2, 3]]"), Value::Boolean(true));
    assert_eq!(ok("{ a: 1, b: 2 } == { b: 2, a: 1 }"), Value::Boolean(true));
    assert_eq!(ok("1 == 1%"), Value::Boolean(false));
    assert_eq!(ok("none == none"), Value::Boolean(true));
    assert_eq!(ok("none != 0"), Value::Boolean(true));
    assert_eq!(ok("a == a"), Value::Boolean(true));
    assert_eq!(ok("geometry.size == geometry.size"), Value::Boolean(true));
    assert_eq!(ok("#0D99FF == #0d99ffff"), Value::Boolean(true));
    let mut env = FakeEnv::new();
    run_in(&mut env, "[1, 2, 3] == [1, 2, 3]").unwrap();
    // The binary node, then the list node and its three items.
    assert_eq!(env.steps, 1 + 4);
}

#[test]
fn things_compare_by_identity() {
    let mut env = FakeEnv::new();
    let a = env.add_thing(FakeThing { name: "a".into(), ..FakeThing::default() });
    let b = env.add_thing(FakeThing { name: "b".into(), ..FakeThing::default() });
    env.vars.insert("a".into(), a);
    env.vars.insert("b".into(), b);
    assert_eq!(run_in(&mut env, "$a == @a").unwrap(), Value::Boolean(true));
    assert_eq!(run_in(&mut env, "$a == $b").unwrap(), Value::Boolean(false));
}

#[test]
fn ordering_compares_one_kind() {
    assert_eq!(ok("1 < 2"), Value::Boolean(true));
    assert_eq!(ok("2 <= 2"), Value::Boolean(true));
    assert_eq!(ok("\"b\" > \"a\""), Value::Boolean(true));
    assert_eq!(ok("\"Z\" < \"a\""), Value::Boolean(true));
    assert_eq!(ok("0 < 50%"), Value::Boolean(true));
    assert_eq!(ok("10 < 20"), Value::Boolean(true));
    assert_eq!(ok("1s >= 1000ms"), Value::Boolean(true));
    assert_eq!(code("10 < 50%"), "R7004");
    assert_eq!(code("1 < \"a\""), "R7006");
}

#[test]
fn membership_in_lists_and_maps() {
    assert_eq!(ok("2 in [1, 2, 3]"), Value::Boolean(true));
    assert_eq!(ok("[2] in [[1], [2]]"), Value::Boolean(true));
    assert_eq!(ok("4 not in [1, 2, 3]"), Value::Boolean(true));
    assert_eq!(ok("none in [1, none]"), Value::Boolean(true));
    assert_eq!(ok("\"a\" in { a: 1 }"), Value::Boolean(true));
    assert_eq!(ok("\"layout.flow\" not in { \"layout.flow\": 1 }"), Value::Boolean(false));
    assert_eq!(code("\"a\" in \"abc\""), "R7006");
}

#[test]
fn logic_short_circuits() {
    assert_eq!(ok("true and false"), Value::Boolean(false));
    assert_eq!(ok("false or true"), Value::Boolean(true));
    assert_eq!(ok("not false"), Value::Boolean(true));
    assert_eq!(ok("false and 1 / 0 == 1"), Value::Boolean(false));
    assert_eq!(ok("true or 1 / 0 == 1"), Value::Boolean(true));
    assert_eq!(code("true and 1 / 0 == 1"), "R7004");
    assert_eq!(code("1 and true"), "R7006");
    assert_eq!(code("not 1"), "R7006");
}

#[test]
fn coalesce_and_conditional_evaluate_one_side() {
    assert_eq!(ok("none ?? 3"), num(3.0));
    assert_eq!(ok("2 ?? 1 / 0"), num(2.0));
    assert_eq!(ok("true ? 1 : 1 / 0"), num(1.0));
    assert_eq!(ok("false ? 1 / 0 : 2"), num(2.0));
    // A test position takes a boolean or a present optional.
    assert_eq!(ok("none ? 1 : 2"), num(2.0));
    assert_eq!(ok("\"x\" ? 1 : 2"), num(1.0));
    let mut env = FakeEnv::new().var("x", Value::None);
    assert!(!truthy_test(&parse("$x"), &mut Locals::new(), &mut env).unwrap());
    assert!(truthy_test(&parse("1 < 2"), &mut Locals::new(), &mut env).unwrap());
}

/// 05 §8.4 item 2, §12 item 2: a test of static type `any` casts to boolean.
#[test]
fn an_any_test_casts_to_boolean() {
    let run_any = |source: &str, value: Value| {
        let mut env = FakeEnv::new().var("a", value);
        env.any_tests = true;
        run_in(&mut env, source)
    };
    assert_eq!(run_any("$a ? 1 : 2", Value::Boolean(false)), Ok(num(2.0)));
    assert_eq!(run_any("match { $a: 1, _: 2 }", Value::Boolean(true)), Ok(num(1.0)));
    for value in [num(5.0), text("x"), Value::None] {
        assert_eq!(run_any("$a ? 1 : 2", value.clone()).unwrap_err().code, "R7006");
        assert_eq!(run_any("match { $a: 1, _: 2 }", value).unwrap_err().code, "R7006");
    }
}

#[test]
fn optional_access_propagates_none() {
    let mut env =
        FakeEnv::new().var("user", Value::None).var("rec", record(&[("a", record(&[("b", num(1.0))]))]));
    assert_eq!(run_in(&mut env, "$user.name").unwrap(), Value::None);
    assert_eq!(run_in(&mut env, "$user.name.first").unwrap(), Value::None);
    assert_eq!(run_in(&mut env, "$user[0]").unwrap(), Value::None);
    assert_eq!(run_in(&mut env, "$user[id: 1]").unwrap(), Value::None);
    assert_eq!(run_in(&mut env, "$user[tree id: 1]").unwrap(), Value::None);
    assert_eq!(run_in(&mut env, "$rec.a.b").unwrap(), num(1.0));
    assert_eq!(run_in(&mut env, "$rec.a.missing").unwrap(), Value::None);
    assert_eq!(run_in(&mut env, "$rec.a.b.c").unwrap(), Value::None);
}

#[test]
fn indexing_never_fails() {
    assert_eq!(ok("[10, 20, 30][1]"), num(20.0));
    assert_eq!(ok("[10, 20, 30][3]"), Value::None);
    assert_eq!(ok("[10, 20, 30][-1]"), Value::None);
    assert_eq!(ok("[10, 20, 30][0.5]"), Value::None);
    assert_eq!(ok("{ a: 1 }[\"a\"]"), num(1.0));
    assert_eq!(ok("{ a: 1 }[\"b\"]"), Value::None);
    assert_eq!(ok("{ a: 1 }.a"), num(1.0));
    assert_eq!(ok("[{ id: 1, n: \"a\" }, { id: 2, n: \"b\" }][id: 2].n"), text("b"));
    assert_eq!(ok("[{ id: 1 }][id: 3]"), Value::None);
    assert_eq!(ok("[{ id: 1, v: none }, { id: 2 }][v: none].id"), num(1.0));
}

#[test]
fn tree_selectors_search_descendants_in_pre_order() {
    let tree = "{ id: \"r\", children: [{ id: \"a\", children: [{ id: \"b\", children: [] }] }, { id: \"b\", children: [] }] }";
    assert_eq!(ok(&format!("{tree}[tree id: \"b\"] == {{ id: \"b\", children: [] }}")), Value::Boolean(true));
    assert_eq!(ok(&format!("{tree}[tree id: \"a\"].children[0].id")), text("b"));
    // The root itself never matches.
    assert_eq!(ok(&format!("{tree}[tree id: \"r\"]")), Value::None);
    let path = crate::eval::select::tree_path(&ok(tree), "id", &text("b"));
    assert_eq!(path, Some(vec![0, 0]));
}

#[test]
fn match_forms_and_patterns() {
    assert_eq!(ok("match md { sm: 28, md: 36, lg: 44 }"), num(36.0));
    assert_eq!(ok("match lg { sm | md: 1, _: 2 }"), num(2.0));
    assert_eq!(ok("match (primary, true) { (primary, true): 0.5, _: 1 }"), num(0.5));
    assert_eq!(ok("match (primary, false) { (primary, true) | (secondary, false): 0.5, _: 1 }"), num(1.0));
    assert_eq!(ok("match { 1 > 2: \"a\", 2 > 1: \"b\", _: \"c\" }"), text("b"));
    assert_eq!(ok("match none { none: 1, _: 2 }"), num(1.0));
    assert_eq!(ok("match 50% { 50%: 1, _: 2 }"), num(1.0));
    assert_eq!(ok("match \"x\" { number: 1, text: 2, _: 3 }"), num(2.0));
    assert_eq!(ok("match 5 { length: 1, _: 2 }"), num(1.0));
    assert_eq!(ok("match [1] { map: 1, list: 2, _: 3 }"), num(2.0));
    assert_eq!(ok("match ({ x: 1, y: 2, z: 3 }) { desen::Point: 1, _: 2 }"), num(1.0));
    assert_eq!(ok("match ({ x: 1 }) { desen::Point: 1, _: 2 }"), num(2.0));
    assert_eq!(ok("match structure.each { structure.each: 1, _: 2 }"), num(1.0));
    assert_eq!(code("match c { a: 1, b: 2 }"), "R7006");
}

#[test]
fn match_type_tests_see_expr_values_and_named_types() {
    let mut env = FakeEnv::new().var("e", parse("$x + 1")).var("v", num(1.0));
    assert_eq!(run_in(&mut env, "match $e { expr: false, _: true }").unwrap(), Value::Boolean(false));
    assert_eq!(run_in(&mut env, "match $v { expr: false, _: true }").unwrap(), Value::Boolean(true));
    env.types = Types::new().with("Size", Type::symbols(["sm", "md"]));
    env.vars.insert("s".into(), sym("md"));
    assert_eq!(run_in(&mut env, "match $s { Size: 1, _: 2 }").unwrap(), num(1.0));
    env.vars.insert("s".into(), sym("xl"));
    assert_eq!(run_in(&mut env, "match $s { Size: 1, _: 2 }").unwrap(), num(2.0));
}

#[test]
fn select_match_arm_returns_the_first_accepting_arm() {
    let mut env = FakeEnv::new().var("n", num(3.0));
    let node = parse("match { $n > 5: 1, $n > 2: 2, _: 3 }");
    let arm = select_match_arm(node.as_node().unwrap(), &mut Locals::new(), &mut env).unwrap();
    assert_eq!(arm, Some(1));
    let node = parse("match $n { 1: 1, 2: 2 }");
    assert_eq!(select_match_arm(node.as_node().unwrap(), &mut Locals::new(), &mut env).unwrap(), None);
}

#[test]
fn interpolation_writes_values_positionally() {
    let mut env = FakeEnv::new().var("big", num(1e21)).var("small", num(1e-7)).var("n", Value::None);
    assert_eq!(run_in(&mut env, "\"{$big}\"").unwrap(), text("1000000000000000000000"));
    assert_eq!(run_in(&mut env, "\"{$small}\"").unwrap(), text("0.0000001"));
    assert_eq!(run_in(&mut env, "\"[{$n}]\"").unwrap(), text("[]"));
    assert_eq!(ok("\"{1 + 1} items\""), text("2 items"));
    assert_eq!(ok("\"{-0.5}\""), text("-0.5"));
    assert_eq!(ok("\"{#0d99ff}\""), text("#0D99FF"));
    assert_eq!(ok("\"{#0D99FF80}\""), text("#0D99FF80"));
    assert_eq!(ok("\"{vertical}\""), text("vertical"));
    assert_eq!(ok("\"{geometry.size.width}\""), text("geometry.size.width"));
    assert_eq!(code("\"{true}\""), "R7006");
    assert_eq!(code("\"{1s}\""), "R7006");
    assert_eq!(crate::eval::positional(1.5e300).len(), 301);
    assert_eq!(crate::eval::positional(-1.25e-10), "-0.000000000125");
}

#[test]
fn names_come_from_locals_then_the_environment() {
    let mut env = FakeEnv::new().var("x", num(1.0));
    let mut locals = Locals::new();
    locals.bind("y".into(), num(2.0));
    assert_eq!(evaluate(&parse("$x + $y"), &mut locals, &mut env).unwrap(), num(3.0));
    assert_eq!(run_in(&mut env, "$missing").unwrap_err().code, "D1006");
    assert_eq!(run_in(&mut env, "var(colors.primary)").unwrap(), text("colors.primary"));
}

#[test]
fn capability_reads_go_through_the_environment() {
    let mut env = FakeEnv::new();
    env.things[0].capabilities.insert("data.schema.entries".into(), list(vec![num(1.0)]));
    env.things[0].capabilities.insert("layout.distribution.padding".into(), record(&[("start", num(8.0))]));
    let child = FakeThing {
        id: Some("c".into()),
        name: "child".into(),
        parent: Some(0),
        bounds: Some(rect(0.0, 0.0, 10.0, 10.0)),
        state: BTreeMap::from([("atBottom".to_string(), Value::Boolean(true))]),
        ..FakeThing::default()
    };
    env.add_thing(child);
    assert_eq!(run_in(&mut env, "count(self.data.schema.entries)").unwrap(), num(1.0));
    // The rest of the path after the capability is member access.
    assert_eq!(run_in(&mut env, "self.layout.distribution.padding.start").unwrap(), num(8.0));
    assert_eq!(run_in(&mut env, "@{\"c\"}.geometry.space.bounds(viewport).width").unwrap(), num(10.0));
    assert_eq!(run_in(&mut env, "@{\"none\"}.geometry.space.bounds(viewport)").unwrap(), Value::None);
    assert_eq!(run_in(&mut env, "@{none}.geometry.space.bounds(viewport)").unwrap(), Value::None);
    assert_eq!(run_in(&mut env, "@child.parent == self").unwrap(), Value::Boolean(true));
    assert_eq!(run_in(&mut env, "@child.parent.data.schema.entries[0]").unwrap(), num(1.0));
    assert_eq!(run_in(&mut env, "@child.$atBottom").unwrap(), Value::Boolean(true));
    assert_eq!(
        run_in(&mut env, "@child.geometry.space.convert({ x: 1, y: 2 }, viewport, local).x").unwrap(),
        num(1001.0)
    );
    assert_eq!(run_in(&mut env, "parent").unwrap(), Value::None);
}

#[test]
fn event_fields_and_calls() {
    let mut env = FakeEnv::new();
    env.event = record(&[("value", text("new")), ("previous", Value::None)]);
    assert_eq!(run_in(&mut env, "event.value").unwrap(), text("new"));
    assert_eq!(run_in(&mut env, "event.previous != none").unwrap(), Value::Boolean(false));
    assert_eq!(run_in(&mut env, "event.position(viewport).x").unwrap(), num(10.0));
}

#[test]
fn nodes_that_are_not_values_keep_their_check_codes() {
    let hole = crate::syntax::node::hole();
    assert_eq!(evaluate(&hole, &mut Locals::new(), &mut FakeEnv::new()).unwrap_err().code, "D6203");
    let action = crate::syntax::parse_value("events.on.press", "set $x = 1").unwrap();
    assert_eq!(evaluate(&action, &mut Locals::new(), &mut FakeEnv::new()).unwrap_err().code, "D2707");
    assert_eq!(code("nope(1)"), "D2602");
    assert_eq!(code("count(1, 2, 3)"), "D2601");
}

#[test]
fn every_node_costs_a_step_and_the_budget_stops_evaluation() {
    let mut env = FakeEnv::new();
    run_in(&mut env, "1 + 2").unwrap();
    assert_eq!(env.steps, 1);
    let mut env = FakeEnv::new().var("x", num(1.0));
    run_in(&mut env, "$x + $x * $x").unwrap();
    assert_eq!(env.steps, 5);
    let mut env = FakeEnv::new();
    env.budget = 10;
    let error = run_in(&mut env, "count(filter(range(100), $i -> $i > 50))").unwrap_err();
    assert_eq!(error.code, "R7201");
    for (source, steps) in [("$map.a.x", 3), ("$map[$key].x", 4)] {
        let mut env =
            FakeEnv::new().var("map", record(&[("a", record(&[("x", num(7.0))]))])).var("key", text("a"));
        assert_eq!(run_in(&mut env, source), Ok(num(7.0)));
        assert_eq!(env.steps, steps, "{source}");
        env.steps = 0;
        env.budget = steps - 1;
        assert_eq!(run_in(&mut env, source).unwrap_err().code, "R7201");
    }
    let mut env = FakeEnv::new();
    let error = run_in(&mut env, "$target[$index]").unwrap_err();
    assert_eq!(error.message, "No `$target`.", "target failure precedes the index");
    assert_eq!(env.steps, 2);
}

#[test]
fn deep_values_hit_the_nesting_limit_without_crashing() {
    let deep = "[".repeat(120) + &"]".repeat(120);
    let mut env = FakeEnv::new().var("d", ok(&deep));
    let value = run_in(&mut env, "[[[$d, $d]]]").unwrap();
    assert!(crate::eval::limits::nesting(&value) > 120);
    let mut nested = Value::list(Vec::new());
    for _ in 0..300 {
        nested = Value::list(vec![nested]);
    }
    let mut env = FakeEnv::new().var("d", nested);
    assert_eq!(run_in(&mut env, "[$d]").unwrap_err().code, "R7008");
}

/// A list or record literal is one step (05 §13.4), so checking its nesting
/// must not walk the values it holds: containers know their depth.
#[test]
fn wrapping_a_large_value_costs_the_same_as_a_small_one() {
    let big = Value::list((0..200_000).map(|i| num(f64::from(i))).collect());
    let started = std::time::Instant::now();
    let mut env = FakeEnv::new().var("big", big);
    for source in [
        "count(map(range(5000), $i -> [$big]))",
        "count(map(range(5000), $i -> { a: $big }))",
        "count(map(range(5000), $i -> $big))",
        "count(to-map(range(5000), $i -> \"{$i}\", $i -> $big))",
    ] {
        assert_eq!(run_in(&mut env, source), Ok(num(5000.0)), "{source}");
    }
    let seconds = started.elapsed().as_secs_f64();
    assert!(seconds < 2.0, "took {seconds} s");
    let steps = env.steps;
    let mut small = FakeEnv::new().var("big", Value::list(Vec::new()));
    run_in(&mut small, "count(map(range(5000), $i -> [$big]))").unwrap();
    run_in(&mut small, "count(map(range(5000), $i -> { a: $big }))").unwrap();
    run_in(&mut small, "count(map(range(5000), $i -> $big))").unwrap();
    run_in(&mut small, "count(to-map(range(5000), $i -> \"{$i}\", $i -> $big))").unwrap();
    assert_eq!(small.steps, steps, "the steps do not depend on what the lists hold");

    let literal = parse(
        "map(range(1000), $i -> { a: $i, b: $i, c: $i, d: $i, e: $i, f: $i, g: $i, h: $i, i: $i, j: $i, k: $i, l: $i, m: $i })",
    );
    let mut env = FakeEnv::new();
    crate::value::RECORD_GROWTHS.with(|growths| growths.set(0));
    let value = evaluate(&literal, &mut Locals::new(), &mut env).unwrap();
    let growths = crate::value::RECORD_GROWTHS.with(std::cell::Cell::get);
    let Value::List(items) = value else { panic!("record list") };
    assert_eq!(items.len(), 1000);
    for (i, item) in items.iter().enumerate() {
        let Value::Record(record) = item else { panic!("record") };
        let keys: Vec<&str> = record.iter().map(|(key, _)| &**key).collect();
        assert_eq!(keys, ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m"]);
        assert!(record.iter().all(|(_, value)| value == &num(i as f64)));
    }
    assert_eq!(env.steps, 17_002);
    let mut bounded = FakeEnv::new();
    bounded.budget = 17_001;
    assert_eq!(evaluate(&literal, &mut Locals::new(), &mut bounded).unwrap_err().code, "R7201");
    assert_eq!(bounded.steps, 17_002);
    let mut missing = FakeEnv::new();
    let error = run_in(&mut missing, "{ a: $first, b: $second }").unwrap_err();
    assert_eq!(error.message, "No `$first`.");
    assert_eq!(missing.steps, 2);
    assert_eq!(growths, 0, "known record literal size avoids growing populated storage");
}

#[test]
fn colors_are_plain_values() {
    assert_eq!(ok("#FF000080"), Value::Color(Color { r: 255, g: 0, b: 0, a: 128 }));
}

/// 05 §3.6 item 1: a file reads its name, MIME type and size, and is equal
/// only to itself; this build decodes no images, so `image` on a PNG is
/// R7403. A file is a reference: not JSON (05 §15.3) and not storable.
#[test]
fn file_values_read_their_fields() {
    let vector = Value::File(FileRef::new("dot.svg", "image/svg+xml", b"<svg/>".to_vec()));
    let image = Value::File(FileRef::new("logo.png", "image/png", b"\x89PNG\r\n\x1a\nrest".to_vec()));
    let mut env = FakeEnv::new().var("v", vector.clone()).var("i", image);
    let mut run = |source: &str| run_in(&mut env, source).map_err(|e| e.code);
    assert_eq!(run("$v.name"), Ok(text("dot.svg")));
    assert_eq!(run("$v.type"), Ok(text("image/svg+xml")));
    assert_eq!(run("$v.size"), Ok(num(6.0)));
    assert_eq!(run("$v.image"), Ok(Value::None));
    assert_eq!(run("$i.image"), Err("R7403"));
    assert_eq!(run("$i.size > $v.size"), Ok(Value::Boolean(true)));
    assert_eq!(run("$v == $v"), Ok(Value::Boolean(true)));
    assert_eq!(run("$v == $i"), Ok(Value::Boolean(false)));
    assert_eq!(run("match $v { file: 1, _: 2 }"), Ok(num(1.0)));
    assert_eq!(run("format-json($v)"), Err("R7006"));
    assert!(crate::runtime::persist::encode(&vector).is_err());
}
