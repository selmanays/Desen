//! The function library (spec 05 §15).

use super::*;
use crate::eval::CallStatics;
use crate::value::Color;

fn b(x: bool) -> Value {
    Value::Boolean(x)
}

fn texts(items: &[&str]) -> Value {
    list(items.iter().map(|t| text(t)).collect())
}

fn nums(items: &[f64]) -> Value {
    list(items.iter().map(|x| num(*x)).collect())
}

#[test]
fn math() {
    assert_eq!(ok("abs(-3)"), num(3.0));
    assert_eq!(ok("abs(-5deg)"), Value::Angle(5.0));
    assert_eq!(ok("abs(50% - 10)"), Value::Length { px: 10.0, pct: 50.0 });
    assert_eq!(ok("floor(2.7)"), num(2.0));
    assert_eq!(ok("floor(-2.5)"), num(-3.0));
    assert_eq!(ok("floor(17, 5)"), num(15.0));
    assert_eq!(ok("ceil(2.1)"), num(3.0));
    assert_eq!(ok("round(2.5)"), num(3.0));
    assert_eq!(ok("round(-2.5)"), num(-3.0));
    assert_eq!(ok("round(1250ms, 1s)"), Value::Duration(1000.0));
    assert_eq!(ok("round(33.4% + 2.6)"), Value::Length { px: 3.0, pct: 33.0 });
    assert_eq!(ok("floor(33.4% + 2.6, 10%)"), Value::Length { px: 2.6, pct: 30.0 });
    assert_eq!(code("floor(5, 0)"), "R7005");
    assert_eq!(code("floor(5%, 50% + 1)"), "R7005");
    assert_eq!(ok("min(3, 1, 2)"), num(1.0));
    assert_eq!(ok("max([3, 1, 2])"), num(3.0));
    assert_eq!(ok("min([])"), Value::None);
    assert_eq!(ok("min(5, 10deg)"), Value::Angle(5.0));
    assert_eq!(code("min(10, 50%)"), "R7004");
    assert_eq!(ok("clamp(5, 0, 3)"), num(3.0));
    assert_eq!(ok("clamp(-1, 0, 3)"), num(0.0));
    assert_eq!(ok("clamp(5, 4, 2)"), num(4.0));
    assert_eq!(ok("mod(-1, 3)"), num(2.0));
    assert_eq!(ok("mod(5, -3)"), num(-1.0));
    assert_eq!(ok("mod(370deg, 360deg)"), Value::Angle(10.0));
    assert_eq!(code("mod(1, 0)"), "R7004");
    assert_eq!(ok("sqrt(9)"), num(3.0));
    assert_eq!(code("sqrt(-1)"), "R7005");
    assert_eq!(ok("pow(0, 0)"), num(1.0));
    assert_eq!(ok("pow(2, 10)"), num(1024.0));
    assert_eq!(ok("pow(-2, 3)"), num(-8.0));
    assert_eq!(code("pow(-2, 0.5)"), "R7004");
    assert_eq!(ok("sin(90deg)"), num(1.0));
    assert_eq!(ok("cos(180)"), num(-1.0));
    assert_eq!(ok("sin(180deg)"), num(0.0));
    assert_eq!(ok("atan2(1, 0)"), Value::Angle(90.0));
    assert_eq!(ok("atan2(0, 0)"), Value::Angle(0.0));
    assert_eq!(ok("atan2(0, -1)"), Value::Angle(180.0));
}

/// Evaluates `source` with the checker's choice of `form` and its result
/// type recorded for its outermost call.
fn run_typed(source: &str, form: usize, result: Type) -> EvalResult<Value> {
    let value = parse(source);
    let mut env = FakeEnv::new();
    if let Some(statics) = env.statics.entry(&value) {
        statics.call = Some(CallStatics { form, result });
    }
    evaluate(&value, &mut Locals::new(), &mut env)
}

fn run_form(source: &str, form: usize) -> EvalResult<Value> {
    run_typed(source, form, Type::Any)
}

/// 05 §14.2 item 3: a call runs the form the checker chose, whatever its
/// runtime arguments would fit, and an argument that does not fit the
/// chosen form fails as its `any` cast would (R7006).
#[test]
fn a_call_runs_the_recorded_form() {
    let inside = "inside(rect(1, 1, 3, 2), rect(0, 0, 3, 3))";
    assert_eq!(run_form(inside, 0), Ok(b(false)));
    assert_eq!(run_form(inside, 1), Ok(b(true)), "the Point form tests the corner");
    assert_eq!(run_form("inside(point(1, 1), rect(0, 0, 3, 3))", 0).unwrap_err().code, "R7006");
    assert_eq!(run_form("count({ a: 1 })", 1), Ok(num(1.0)));
    assert_eq!(run_form("count({ a: 1 })", 0).unwrap_err().code, "R7006");
    assert_eq!(run_form("count(\"abc\")", 0).unwrap_err().code, "R7006");
    assert_eq!(run_form("index-of(\"abc\", \"b\")", 1), Ok(num(1.0)));
    assert_eq!(run_form("index-of(\"abc\", \"b\")", 0).unwrap_err().code, "R7006");
    assert_eq!(run_form("slice(\"abc\", 1)", 0).unwrap_err().code, "R7006");
    assert_eq!(run_form("slice([1, 2], 1)", 1).unwrap_err().code, "R7006");
}

#[test]
fn geometry() {
    assert_eq!(ok("point(1, 2)"), point(1.0, 2.0));
    assert_eq!(ok("rect(10, 10, -4, 5)"), rect(6.0, 10.0, 4.0, 5.0));
    assert_eq!(ok("rect(point(5, 1), point(2, 4))"), rect(2.0, 1.0, 3.0, 3.0));
    assert_eq!(ok("intersects(rect(0, 0, 10, 10), rect(10, 10, 5, 5))"), b(true));
    assert_eq!(ok("intersects(rect(0, 0, 10, 10), none)"), b(false));
    assert_eq!(ok("inside(point(10, 0), rect(0, 0, 10, 10))"), b(true));
    assert_eq!(ok("inside(point(11, 0), rect(0, 0, 10, 10))"), b(false));
    assert_eq!(ok("inside(point(5, 5), none)"), b(false));
    assert_eq!(ok("inside(none, rect(0, 0, 1, 1))"), b(false));
    // The Rect form comes first (05 §15.2): a Rect `p` lies wholly inside.
    assert_eq!(ok("inside(rect(1, 1, 2, 2), rect(0, 0, 3, 3))"), b(true));
    assert_eq!(ok("inside(rect(1, 1, 3, 2), rect(0, 0, 3, 3))"), b(false));
    assert_eq!(ok("inside(rect(4, 4, 1, 1), rect(0, 0, 3, 3))"), b(false));
    assert_eq!(ok("inside({ x: 3, y: 3, width: -3, height: -3 }, rect(0, 0, 3, 3))"), b(true));
    let mut env = FakeEnv::new().var("p", text("corner"));
    assert_eq!(run_in(&mut env, "inside($p, rect(0, 0, 3, 3))").unwrap_err().code, "R7006");
    assert_eq!(ok("intersection(rect(0, 0, 10, 10), rect(5, 5, 10, 10))"), rect(5.0, 5.0, 5.0, 5.0));
    assert_eq!(ok("intersection(rect(0, 0, 10, 10), rect(10, 0, 5, 5))"), rect(10.0, 0.0, 0.0, 5.0));
    assert_eq!(ok("intersection(rect(0, 0, 1, 1), rect(5, 5, 1, 1))"), Value::None);
    assert_eq!(ok("union(rect(0, 0, 1, 1), rect(5, 5, 1, 1))"), rect(0.0, 0.0, 6.0, 6.0));
    assert_eq!(ok("union([rect(0, 0, 1, 1), rect(-1, 2, 1, 1)])"), rect(-1.0, 0.0, 2.0, 3.0));
    assert_eq!(ok("union([])"), Value::None);
}

#[test]
fn text_functions_are_grapheme_aligned() {
    assert_eq!(ok("trim(\"\\t  a b \\n\")"), text("a b"));
    assert_eq!(ok("starts-with(\"hello\", \"he\")"), b(true));
    assert_eq!(ok("starts-with(\"hello\", \"\")"), b(true));
    assert_eq!(ok("ends-with(\"hello\", \"lo\")"), b(true));
    assert_eq!(ok("contains(\"hello\", \"ell\")"), b(true));
    // `e` + combining acute is one grapheme, so `e` alone does not match.
    let mut env = FakeEnv::new().var("t", Value::Text(Rc::from("cafe\u{301}!")));
    assert_eq!(run_in(&mut env, "contains($t, \"e\")").unwrap(), b(false));
    assert_eq!(run_in(&mut env, "ends-with($t, \"!\")").unwrap(), b(true));
    assert_eq!(run_in(&mut env, "count($t)").unwrap(), num(5.0));
    assert_eq!(run_in(&mut env, "slice($t, 3, 4)").unwrap(), text("e\u{301}"));
    assert_eq!(ok("split(\"a,b,,c\", \",\")"), texts(&["a", "b", "", "c"]));
    assert_eq!(ok("split(\"\", \",\")"), texts(&[""]));
    assert_eq!(ok("split(\"\", \"\")"), texts(&[]));
    assert_eq!(ok("split(\"ab\", \"\")"), texts(&["a", "b"]));
    assert_eq!(ok("join([\"a\", \"b\"], \", \")"), text("a, b"));
    assert_eq!(ok("join([\"a\", \"b\"])"), text("ab"));
    assert_eq!(ok("replace(\"aaa\", \"aa\", \"b\")"), text("ba"));
    assert_eq!(ok("replace(\"abc\", \"\", \"x\")"), text("abc"));
    assert_eq!(ok("fill(\"Hi [name], [[x] [missing]\", { name: \"Ada\" })"), text("Hi Ada, [x] [missing]"));
    assert_eq!(ok("fill(\"[n] items\", { n: 3 })"), text("3 items"));
    assert_eq!(code("fill(\"[b]\", { b: true })"), "R7006");
    assert_eq!(ok("index-of(\"hello\", \"l\")"), num(2.0));
    assert_eq!(ok("index-of(\"hello\", \"\")"), num(0.0));
    assert_eq!(ok("index-of(\"hello\", \"z\")"), Value::None);
}

#[test]
fn json_in_and_out() {
    assert_eq!(
        ok("format-json({ a: [1, true, none], b: \"x\\n\", c: sm })"),
        text("{\"a\":[1,true,null],\"b\":\"x\\n\",\"c\":\"sm\"}")
    );
    assert_eq!(ok("format-json(#0D99FF)"), text("\"#0D99FF\""));
    assert_eq!(code("format-json(50%)"), "R7006");
    assert_eq!(
        ok(r#"parse("\{\"a\": [1, 2.5, null]\}", json)"#),
        record(&[("a", list(vec![num(1.0), num(2.5), Value::None]))])
    );
    assert_eq!(ok(r#"parse("\{\"a\": 1, \"a\": 2\}", json)"#), Value::None);
    assert_eq!(ok(r#"parse("[\"\\u0065\u{301}\"]", json)"#), list(vec![text("\u{E9}")]));
    assert_eq!(ok("parse(\"9007199254740993\", json)"), Value::None);
    assert_eq!(ok("parse(\"9007199254740992\", json)"), num(9007199254740992.0));
    assert_eq!(ok("parse(\"1e300\", json)"), num(1e300));
    assert_eq!(ok("parse(\"[\", json)"), Value::None);
    assert_eq!(ok("parse(\"#0d9\", hex-color)"), Value::Color(Color { r: 0, g: 0xDD, b: 0x99, a: 255 }));
    assert_eq!(
        ok("parse(\" 0D99FF80 \", hex-color)"),
        Value::Color(Color { r: 0x0D, g: 0x99, b: 0xFF, a: 0x80 })
    );
    assert_eq!(ok("parse(\"#12\", hex-color)"), Value::None);
    assert_eq!(ok("parse(\" top-left \", symbol-name)"), sym("top-left"));
    assert_eq!(ok("parse(\"text\", symbol-name)"), Value::None);
    assert_eq!(ok("parse(\"Top\", symbol-name)"), Value::None);
    assert_eq!(ok("parse(\" a.b@c-d.io \", email)"), text("a.b@c-d.io"));
    assert_eq!(ok("parse(\"a@-b.io\", email)"), Value::None);
    assert_eq!(code("parse(\"1\", numeric)"), "R7403");
}

#[test]
fn collections() {
    assert_eq!(ok("count([1, 2])"), num(2.0));
    assert_eq!(ok("count({ a: 1 })"), num(1.0));
    assert_eq!(ok("count([1, 2, 3], $x -> $x > 1)"), num(2.0));
    assert_eq!(ok("first([])"), Value::None);
    assert_eq!(ok("last([1, 2])"), num(2.0));
    assert_eq!(ok("find([1, 5, 7], $x -> $x > 4)"), num(5.0));
    assert_eq!(ok("find-index([1, 5, 7], $x -> $x > 4)"), num(1.0));
    assert_eq!(ok("find-index([1], $x -> $x > 4)"), Value::None);
    assert_eq!(ok("index-of([[1], [2]], [2])"), num(1.0));
    assert_eq!(ok("filter([1, 2, 3, 4], ($x, $i) -> $i > 1)"), nums(&[3.0, 4.0]));
    assert_eq!(ok("map([1, 2], $x -> $x * 10)"), nums(&[10.0, 20.0]));
    assert_eq!(ok("all([], $x -> false)"), b(true));
    assert_eq!(ok("some([], $x -> true)"), b(false));
    assert_eq!(ok("some([1, 2], $x -> $x == 2)"), b(true));
    assert_eq!(ok("reverse([1, 2, 3])"), nums(&[3.0, 2.0, 1.0]));
    assert_eq!(ok("slice([1, 2, 3, 4], 1)"), nums(&[2.0, 3.0, 4.0]));
    assert_eq!(ok("slice([1, 2, 3, 4], -2)"), nums(&[3.0, 4.0]));
    assert_eq!(ok("slice([1, 2, 3, 4], 1.9, 3.2)"), nums(&[2.0, 3.0]));
    assert_eq!(ok("slice([1, 2, 3, 4], 3, 1)"), nums(&[]));
    assert_eq!(ok("slice([1, 2, 3, 4], 0, 99)"), nums(&[1.0, 2.0, 3.0, 4.0]));
    assert_eq!(ok("slice(\"hello\", 1, -1)"), text("ell"));
    assert_eq!(ok("concat([1], [], [2, 3])"), nums(&[1.0, 2.0, 3.0]));
    assert_eq!(ok("flatten([[1], [2, [3]]])"), list(vec![num(1.0), num(2.0), nums(&[3.0])]));
    assert_eq!(ok("compact([1, none, 2])"), nums(&[1.0, 2.0]));
    assert_eq!(ok("unique([1, 2, 1, [3], [3]])"), list(vec![num(1.0), num(2.0), nums(&[3.0])]));
    assert_eq!(ok("unique([1, 2, 3, 4], $x -> mod($x, 2))"), nums(&[1.0, 2.0]));
    assert_eq!(
        ok("group-by([1, 2, 3, 4], $x -> mod($x, 2) == 0)"),
        list(vec![
            record(&[("key", b(false)), ("items", nums(&[1.0, 3.0]))]),
            record(&[("key", b(true)), ("items", nums(&[2.0, 4.0]))]),
        ])
    );
    assert_eq!(ok("sum([1, 2, 3])"), num(6.0));
    assert_eq!(ok("sum([])"), num(0.0));
    // An empty list gives the zero value of the call's N (05 §15.4).
    assert_eq!(run_typed("sum([])", 0, Type::Duration), Ok(Value::Duration(0.0)));
    assert_eq!(run_typed("sum([], $i -> $i.a)", 1, Type::Angle), Ok(Value::Angle(0.0)));
    assert_eq!(run_typed("sum([])", 0, Type::Length), Ok(num(0.0)));
    assert_eq!(run_typed("sum([])", 0, Type::Any), Ok(num(0.0)), "no argument bound N");
    assert_eq!(ok("sum([1s, 2s])"), Value::Duration(3000.0));
    assert_eq!(ok("sum([{ p: 2 }, { p: 3 }], $i -> $i.p)"), num(5.0));
    assert_eq!(ok("keys({ b: 1, a: 2 })"), texts(&["b", "a"]));
    assert_eq!(ok("values({ b: 1, a: 2 })"), nums(&[1.0, 2.0]));
    assert_eq!(ok("entries({ b: 1 })"), list(vec![record(&[("key", text("b")), ("value", num(1.0))])]));
    assert_eq!(
        ok("to-map([\"a\", \"b\", \"a\"], $x -> $x, ($x, $i) -> $i)"),
        record(&[("a", num(2.0)), ("b", num(1.0))])
    );
    assert_eq!(ok("keys(to-map([\"b\", \"a\", \"b\"], $x -> $x))"), texts(&["b", "a"]));
    assert_eq!(ok("range(3)"), nums(&[0.0, 1.0, 2.0]));
    assert_eq!(ok("range(5, 0, -2)"), nums(&[5.0, 3.0, 1.0]));
    assert_eq!(ok("range(0)"), nums(&[]));
    assert_eq!(code("range(0, 1, 0)"), "R7005");
    assert_eq!(code("range(2000000)"), "R7007");
}

/// `unique` and `group-by` compare by deep equality (05 §7.2): numbers and
/// angles of the same degrees are one key, records compare as maps.
#[test]
fn deduplication_follows_deep_equality() {
    assert_eq!(
        ok("unique([1, 1deg, 1ms, { a: 1, b: [2] }, { b: [2deg], a: 1 }, [1], [1deg], 50%, 50% + 0])"),
        list(vec![
            num(1.0),
            Value::Duration(1.0),
            record(&[("a", num(1.0)), ("b", nums(&[2.0]))]),
            nums(&[1.0]),
            Value::Length { px: 0.0, pct: 50.0 },
        ])
    );
    assert_eq!(
        ok("count(unique([parse-expr(\"$a + 1\"), parse-expr(\"$a + 1\"), parse-expr(\"$a + 1deg\")]))"),
        num(2.0)
    );
    assert_eq!(
        ok("group-by([1, 2, 3], $x -> { k: $x > 1 })"),
        list(vec![
            record(&[("key", record(&[("k", b(false))])), ("items", nums(&[1.0]))]),
            record(&[("key", record(&[("k", b(true))])), ("items", nums(&[2.0, 3.0]))]),
        ])
    );
}

/// Building a map and deduplicating cost about n log n, so the step budget
/// bounds how long they run (05 §14.8, 07 §16).
#[test]
fn large_maps_and_deduplication_stay_fast() {
    let started = std::time::Instant::now();
    let n = 100_000;
    let expected = num(f64::from(n));
    assert_eq!(ok(&format!("count(to-map(range({n}), $i -> \"{{$i}}\"))")), expected);
    assert_eq!(
        ok(&format!("count(parse(format-json(to-map(range({n}), $i -> \"{{$i}}\")), json))")),
        expected
    );
    assert_eq!(ok(&format!("count(unique(range({n})))")), expected);
    assert_eq!(ok(&format!("count(unique(range({n}), $i -> {{ a: [$i] }}))")), expected);
    assert_eq!(ok(&format!("count(group-by(range({n}), $i -> \"{{$i}}\"))")), expected);
    let seconds = started.elapsed().as_secs_f64();
    assert!(seconds < 20.0, "took {seconds} s");
}

#[test]
fn a_lambda_runs_once_per_element_even_after_a_match() {
    // The division fails on the third element although the second matches.
    assert_eq!(code("find([1, 2, 0], $x -> 2 / $x == 1)"), "R7004");
    assert_eq!(code("some([1, 2, 0], $x -> 2 / $x == 1)"), "R7004");
}

#[test]
fn sort_is_stable_and_puts_none_last() {
    assert_eq!(ok("sort([3, 1, 2])"), nums(&[1.0, 2.0, 3.0]));
    assert_eq!(ok("sort([3, 1, 2], descending)"), nums(&[3.0, 2.0, 1.0]));
    assert_eq!(ok("sort([\"b\", \"B\", \"a\"])"), texts(&["B", "a", "b"]));
    assert_eq!(ok("sort([true, false])"), list(vec![b(false), b(true)]));
    assert_eq!(ok("sort([md, lg, sm])"), list(vec![sym("lg"), sym("md"), sym("sm")]));
    assert_eq!(ok("sort([2, none, 1], descending)"), list(vec![num(2.0), num(1.0), Value::None]));
    assert_eq!(
        ok("sort([{ k: 1, n: \"a\" }, { k: 0, n: \"b\" }, { k: 1, n: \"c\" }], $x -> $x.k)"),
        list(vec![
            record(&[("k", num(0.0)), ("n", text("b"))]),
            record(&[("k", num(1.0)), ("n", text("a"))]),
            record(&[("k", num(1.0)), ("n", text("c"))]),
        ])
    );
    assert_eq!(
        ok("sort([{ k: 1, n: \"a\" }, { k: 0, n: \"b\" }, { k: 1, n: \"c\" }], $x -> $x.k, descending)"),
        list(vec![
            record(&[("k", num(1.0)), ("n", text("a"))]),
            record(&[("k", num(1.0)), ("n", text("c"))]),
            record(&[("k", num(0.0)), ("n", text("b"))]),
        ])
    );
    assert_eq!(
        ok("sort([50%, 10%])"),
        list(vec![Value::Length { px: 0.0, pct: 10.0 }, Value::Length { px: 0.0, pct: 50.0 }])
    );
    assert_eq!(code("sort([10, 50%])"), "R7004");
    assert_eq!(code("sort([1, \"a\"])"), "R7006");
}

#[test]
fn colors() {
    let color = |r, g, b, a| Value::Color(Color { r, g, b, a });
    assert_eq!(ok("mix(#000000, #FFFFFF, 0.5)"), color(128, 128, 128, 255));
    assert_eq!(ok("mix(#FF0000, #0000FF00, 0.5)"), color(255, 0, 0, 128));
    assert_eq!(ok("mix(#FF000000, #0000FF00, 0.5)"), color(0, 0, 0, 0));
    assert_eq!(ok("mix(#000000, #FFFFFF, 2)"), color(255, 255, 255, 255));
    assert_eq!(ok("alpha(#0D99FF, 0.5)"), color(13, 153, 255, 128));
    assert_eq!(ok("rgb(13, 153, 255)"), color(13, 153, 255, 255));
    assert_eq!(ok("rgb(300, -5, 1.5, 2)"), color(255, 0, 2, 255));
    assert_eq!(ok("hsl(0deg, 1, 0.5)"), color(255, 0, 0, 255));
    assert_eq!(ok("hsl(480, 1, 0.5)"), color(0, 255, 0, 255));
    assert_eq!(ok("hsl(240deg, 1, 0.25, 0.5)"), color(0, 0, 128, 128));
    assert_eq!(
        ok("rgb-parts(#FF000080)"),
        record(&[("r", num(255.0)), ("g", num(0.0)), ("b", num(0.0)), ("a", num(128.0 / 255.0))])
    );
    assert_eq!(
        ok("hsl-parts(#00FF00)"),
        record(&[("h", Value::Angle(120.0)), ("s", num(1.0)), ("l", num(0.5)), ("a", num(1.0))])
    );
    assert_eq!(ok("hsl-parts(#808080).s"), num(0.0));
    assert_eq!(ok("contrast(#000000, #FFFFFF)"), num(21.0));
    assert_eq!(ok("contrast(#777777, #777777)"), num(1.0));
}

#[test]
fn time() {
    let mut env = FakeEnv::new();
    env.clock = 1_700_000_012_345.0;
    assert_eq!(run_in(&mut env, "now()").unwrap(), Value::Time(1_700_000_012_345.0));
    assert_eq!(run_in(&mut env, "now(1s)").unwrap(), Value::Time(1_700_000_012_000.0));
    assert_eq!(run_in(&mut env, "now(10ms)").unwrap_err().code, "R7005");
    assert_eq!(ok("time(\"1970-01-01T00:00:01.5Z\")"), Value::Time(1500.0));
    assert_eq!(ok("time(\"2026-01-01\")"), Value::Time(1_767_225_600_000.0));
    assert_eq!(ok("time(\"2026-01-01T03:00:00+03:00\")"), Value::Time(1_767_225_600_000.0));
    assert_eq!(ok("time(\"2026-02-29\")"), Value::None);
    assert_eq!(ok("time(\"yarın\")"), Value::None);
    assert_eq!(ok("time(\"2024-02-29T23:59:59.9999Z\")"), Value::Time(1_709_251_199_999.0));
    assert_eq!(ok("diff(time(\"1970-01-02\"), time(\"1970-01-01\"))"), Value::Duration(86_400_000.0));
    assert_eq!(ok("add-time(time(\"1970-01-01\"), 1s)"), Value::Time(1000.0));
    assert_eq!(ok("time(\"1970-01-01\") + 1s - 500ms"), Value::Time(500.0));
    assert_eq!(ok("time(\"1970-01-02\") - time(\"1970-01-01\")"), Value::Duration(86_400_000.0));
    assert_eq!(
        ok("time-parts(time(\"2024-02-29T13:14:15.016Z\"), utc)"),
        record(&[
            ("year", num(2024.0)),
            ("month", num(2.0)),
            ("day", num(29.0)),
            ("hour", num(13.0)),
            ("minute", num(14.0)),
            ("second", num(15.0)),
            ("millisecond", num(16.0)),
            ("weekday", num(4.0)),
        ])
    );
    assert_eq!(ok("time-parts(time(\"1969-12-31T23:59:59.999Z\"), utc).year"), num(1969.0));
    assert_eq!(ok("make-time({ year: 2025, month: 13, day: 1 }, utc) == time(\"2026-01-01\")"), b(true));
    assert_eq!(ok("make-time({ year: 2026, month: 3, day: 0 }, utc) == time(\"2026-02-28\")"), b(true));
    assert_eq!(
        ok("make-time({ year: 2026, month: 1, day: 1, hour: -1 }, utc) == time(\"2025-12-31T23:00:00Z\")"),
        b(true)
    );
    assert_eq!(code("make-time({ year: 2026, month: 1.5, day: 1 }, utc)"), "R7005");
    assert_eq!(code("make-time({ year: 300000, month: 1, day: 1 }, utc)"), "R7004");
    assert_eq!(code("time-parts(time(\"2026-01-01\"))"), "R7403");
    assert_eq!(ok("format-json(time(\"2026-01-01T00:00:00Z\"))"), text("\"2026-01-01T00:00:00.000Z\""));
}

#[test]
fn uid_comes_from_the_environment() {
    let mut env = FakeEnv::new();
    let a = run_in(&mut env, "uid()").unwrap();
    let b = run_in(&mut env, "uid()").unwrap();
    assert_ne!(a, b);
    assert!(matches!(&a, Value::Text(t) if t.len() == 16));
}

#[test]
fn data_paths() {
    let mut env = FakeEnv::new().var("v", ok("{ a: [10, { b: 2 }], \"x.y\": 1 }"));
    assert_eq!(run_in(&mut env, "get($v, [\"a\", 1, \"b\"])").unwrap(), num(2.0));
    assert_eq!(run_in(&mut env, "get($v, [\"x.y\"])").unwrap(), num(1.0));
    assert_eq!(run_in(&mut env, "get($v, [\"a\", 5])").unwrap(), Value::None);
    assert_eq!(run_in(&mut env, "get($v, [])").unwrap(), env.vars["v"]);
    assert_eq!(run_in(&mut env, "put($v, [\"a\", 1, \"b\"], 3).a[1].b").unwrap(), num(3.0));
    assert_eq!(run_in(&mut env, "put($v, [\"c\"], 3).c").unwrap(), num(3.0));
    assert_eq!(
        run_in(&mut env, "put($v, [\"a\", 2], 3).a").unwrap(),
        list(vec![num(10.0), record(&[("b", num(2.0))]), num(3.0)])
    );
    assert_eq!(run_in(&mut env, "put($v, [], 3)").unwrap(), num(3.0));
    assert_eq!(run_in(&mut env, "put($v, [\"a\", 3], 3)").unwrap_err().code, "R7002");
    assert_eq!(run_in(&mut env, "put($v, [\"q\", \"r\"], 3)").unwrap_err().code, "R7002");
    assert_eq!(
        run_in(&mut env, "merge($v, [\"a\", 1], { c: 4 }).a[1]").unwrap(),
        record(&[("b", num(2.0)), ("c", num(4.0))])
    );
    assert_eq!(run_in(&mut env, "merge($v, [\"nope\"], { c: 4 })").unwrap_err().code, "R7002");
    assert_eq!(
        run_in(&mut env, "delete-at($v, [\"a\", 0]).a").unwrap(),
        list(vec![record(&[("b", num(2.0))])])
    );
    assert_eq!(run_in(&mut env, "keys(delete-at($v, [\"x.y\"]))").unwrap(), texts(&["a"]));
    assert_eq!(run_in(&mut env, "delete-at($v, [\"nope\", 1]) == $v").unwrap(), b(true));
}

/// 05 §15.8: `put`, `merge` and `delete-at` walk the static type `T` of
/// their value: a record's steps name its fields and its fields stay, a
/// map's steps create keys, and the result is cast back to `T`.
#[test]
fn data_paths_follow_the_static_type() {
    let t = Type::record([
        (Rc::from("a"), Type::Number),
        (Rc::from("b"), Type::optional(Type::Text)),
        (Rc::from("m"), Type::map(Type::Number)),
    ]);
    let v = "{ a: 1, b: \"x\", m: { k: 1 } }";
    let run = |call: &str| run_typed(&call.replace("V", v), 0, t.clone());
    let with = |a: Value, b: Value, m: Value| record(&[("a", a), ("b", b), ("m", m)]);
    assert_eq!(run("put(V, [\"c\"], 2)").unwrap_err().code, "R7002");
    assert_eq!(run("put(V, [\"a\"], \"y\")").unwrap_err().code, "R7006");
    assert_eq!(run("put(V, [\"a\"], 2)"), Ok(with(num(2.0), text("x"), record(&[("k", num(1.0))]))));
    assert_eq!(
        run("put(V, [\"m\", \"c\"], 2)"),
        Ok(with(num(1.0), text("x"), record(&[("k", num(1.0)), ("c", num(2.0))])))
    );
    assert_eq!(run("merge(V, [], { c: 1 })").unwrap_err().code, "R7006");
    assert_eq!(run("merge(V, [], { a: 2 })"), Ok(with(num(2.0), text("x"), record(&[("k", num(1.0))]))));
    assert_eq!(
        run("merge(V, [\"m\"], { c: 2 })"),
        Ok(with(num(1.0), text("x"), record(&[("k", num(1.0)), ("c", num(2.0))])))
    );
    assert_eq!(run("delete-at(V, [\"b\"])"), Ok(with(num(1.0), Value::None, record(&[("k", num(1.0))]))));
    assert_eq!(run("delete-at(V, [\"a\"])").unwrap_err().code, "R7006");
    assert_eq!(run("delete-at(V, [\"c\"])"), Ok(with(num(1.0), text("x"), record(&[("k", num(1.0))]))));
    assert_eq!(run("delete-at(V, [\"m\", \"k\"])"), Ok(with(num(1.0), text("x"), record(&[]))));
}

#[test]
fn expr_fields_through_get_put_and_expr() {
    let mut env = FakeEnv::new().var("e", parse("f($x, 2)"));
    assert_eq!(run_in(&mut env, "get($e, [\"op\"])").unwrap(), text("call"));
    assert_eq!(run_in(&mut env, "get($e, [\"fn\"])").unwrap(), text("f"));
    assert_eq!(run_in(&mut env, "get($e, [\"args\", 0, \"name\"])").unwrap(), text("x"));
    assert_eq!(run_in(&mut env, "format-expr(put($e, [\"args\", 1], 3))").unwrap(), text("f($x, 3)"));
    assert_eq!(run_in(&mut env, "put($e, [\"fn\"], 3)").unwrap_err().code, "R7006");
    assert_eq!(run_in(&mut env, "format-expr(expr(\"var\", { name: \"y\" }))").unwrap(), text("$y"));
    assert_eq!(run_in(&mut env, "expr(\"var\", { name: \"y\", extra: 1 })").unwrap_err().code, "R7005");
    assert_eq!(run_in(&mut env, "expr(\"nope\", {})").unwrap_err().code, "R7005");
    // `op` is the first argument, not a field of any op's row (05 §15.9).
    assert_eq!(run_in(&mut env, "expr(\"var\", { op: \"var\", name: \"y\" })").unwrap_err().code, "R7005");
}

#[test]
fn every_node_survives_the_field_map() {
    use crate::eval::node_map::{node_fields, node_from_fields};
    let sources = [
        ("x", "$a.b.$c[1][k: 2][tree id: 3](4)"),
        ("x", "@a[1].b"),
        ("x", "@{$i}"),
        ("x", "-$a + (not $b ? 1 : 2) ?? var(c.e)"),
        ("x", "match ($a, $b) { (a | b, _): 1, (c, number): 2, _: 3 }"),
        ("x", "match { $a: 1, _: ui::logo }"),
        ("x", "\"t{$a}\""),
        ("x", "f($x -> $x, ($y, $z) -> [$y, { k: $z }])"),
        (
            "events.on.press",
            "[set $a = 1, let $b = 2, toggle $c, toggle 1 in $d, increment $e by 2, add 1 to $f at 0, remove 1 from $g]",
        ),
        (
            "events.on.press",
            "[show @a, hide @b, focus none, scroll @c to end animated, navigate s { a: 1 } replace, navigate back, open url \"x\", open s, copy 1]",
        ),
        (
            "events.on.press",
            "[invoke m(a: 1), cancel $h, reload $s, emit e { a: 1 }, undo $u, redo $u, clear-history $u, clear-history ?, if $a then [] else [], each $l as $x, $i do [], after 1s do [], every 1s do [], debounce 1s do [], throttle 1s do []]",
        ),
        ("state.local", "{ $a: list<text> = [], $b: { x: number }?,$c: ui::Size | none, $d: desen::Point }"),
        ("structure.parameters", "{ $a: bind boolean = false }"),
        ("events.custom", "[a, b: { x: number }]"),
        ("structure.each", "$items as $x, $i key $x.id"),
        ("data.binding", "{ $s = messages(id: $x) }"),
    ];
    for (key, source) in sources {
        let value = crate::syntax::parse_value(key, source).unwrap_or_else(|d| panic!("{source}: {d:?}"));
        let mut stack = vec![value];
        let mut seen = 0;
        while let Some(value) = stack.pop() {
            match &value {
                Value::Expr(node) => {
                    seen += 1;
                    let fields = node_fields(node);
                    let op = match fields.get("op") {
                        Some(Value::Text(op)) => op.to_string(),
                        other => panic!("no op: {other:?}"),
                    };
                    let rebuilt = node_from_fields(&op, &fields).unwrap_or_else(|e| panic!("{op}: {e}"));
                    assert_eq!(&rebuilt, &**node, "{op}");
                    stack.extend(fields.iter().map(|(_, v)| v.clone()));
                }
                Value::List(items) => stack.extend(items.iter().cloned()),
                Value::Record(record) => stack.extend(record.iter().map(|(_, v)| v.clone())),
                _ => {}
            }
        }
        assert!(seen > 0, "{source}");
    }
}

#[test]
fn documents_single_values() {
    assert_eq!(ok("parse-expr(\"1 +\").value"), Value::None);
    assert_eq!(ok("count(parse-expr(\"1 +\").diagnostics)"), num(1.0));
    assert_eq!(ok("parse-expr(\"1 +\").diagnostics[0].severity"), sym("error"));
    assert_eq!(ok("parse-expr(\"1 +\").diagnostics[0].file"), text(""));
    assert_eq!(ok("format-expr(parse-expr(\"$a+ 1\").value)"), text("$a + 1"));
    assert_eq!(ok("format-expr(3)"), text("3"));
    assert_eq!(code("format-expr(parse-value(\"events.on.press\", \"set $a = 1\").value)"), "R7005");
    assert_eq!(
        ok("parse-value(\"geometry.size.width\", \"100% - 16\").value"),
        Value::Length { px: -16.0, pct: 100.0 }
    );
    assert_eq!(
        ok("parse-key(\"events.on.press\")"),
        record(&[("key", text("events.on.press")), ("diagnostics", list(vec![]))])
    );
    assert_eq!(ok("format-value(\"appearance.fill.color\", #0d99ff, true)"), text("#0D99FF"));
    assert_eq!(ok("format-value(\"x\", { a: [1, 2] }, true)"), text("{ a: [1, 2] }"));
    assert_eq!(code("format-value(\"x\", time(\"2026-01-01\"), true)"), "R7005");
    assert_eq!(ok("check-value(\"x\", \"[1, 2]\").value"), nums(&[1.0, 2.0]));
    assert_eq!(code("lower(\"A\")"), "R7403");
}

#[test]
fn shortcuts_follow_the_platform_and_direction() {
    let format = |os: &str, direction: &str, source: &str| {
        let mut env = FakeEnv::new();
        env.things[0].capabilities.insert("responsive.platform.os".into(), sym(os));
        env.things[0].capabilities.insert("layout.direction".into(), sym(direction));
        run_in(&mut env, source).map_err(|e| e.code)
    };
    assert_eq!(format("macos", "ltr", "format-shortcut(\"mod+shift+z\")"), Ok(text("⇧⌘Z")));
    assert_eq!(format("ios", "ltr", "format-shortcut(\"ctrl+alt+Enter\")"), Ok(text("⌃⌥↩")));
    assert_eq!(format("windows", "ltr", "format-shortcut(\"mod+shift+z\")"), Ok(text("Ctrl+Shift+Z")));
    assert_eq!(format("windows", "ltr", "format-shortcut(\"cmd+Delete\")"), Ok(text("Win+Del")));
    assert_eq!(format("linux", "ltr", "format-shortcut(\"cmd+plus\")"), Ok(text("Super++")));
    assert_eq!(format("linux", "rtl", "format-shortcut(\"alt+ArrowStart\")"), Ok(text("Alt+Right")));
    assert_eq!(format("macos", "ltr", "format-shortcut(\"ArrowStart\")"), Ok(text("←")));
    assert_eq!(format("macos", "ltr", "format-shortcut(\"Space\")"), Ok(text("Space")));
    assert_eq!(format("android", "ltr", "format-shortcut(\"F5\")"), Ok(text("F5")));
    assert_eq!(format("android", "ltr", "format-shortcut(\"Insert\")"), Ok(text("Ins")));
    assert_eq!(format("macos", "ltr", "format-shortcut(\"shift+ß\")"), Ok(text("⇧ß")));
    assert_eq!(format("macos", "ltr", "format-shortcut(\"shift+é\")"), Ok(text("⇧É")));
    assert_eq!(format("macos", "ltr", "format-shortcut(\"Ctrl+z\")"), Err("R7005"));
    assert_eq!(format("macos", "ltr", "format-shortcut(\"mod+cmd+z\")"), Err("R7005"));
}

#[test]
fn every_schema_function_is_known() {
    let names: Vec<&str> = crate::schema::functions().map(|entry| entry.name()).collect();
    assert!(names.len() > 90);
    for name in names {
        if let Err(error) = run(&format!("{name}()")) {
            assert_ne!(error.code, "D2602", "`{name}` is not dispatched");
        }
    }
}

#[test]
fn documents_parse_types_with_the_declaration_grammar() {
    for source in
        ["text", "map<file>", "list<Receipt>?", "{ id: text, values: list<number> }", "left | right"]
    {
        let escaped = source.replace('{', "\\{").replace('}', "\\}");
        let call = format!("parse-type(\"{escaped}\")");
        let actual = ok(&format!("{call}.value"));
        assert_eq!(actual, crate::syntax::parse_type(source).unwrap());
        assert_eq!(ok(&format!("count({call}.diagnostics)")), num(0.0));
        let printed = ok(&format!("format-value(\"type\", {call}.value, true)"));
        let Value::Text(printed) = printed else { panic!("type text") };
        assert_eq!(crate::syntax::parse_type(&printed).unwrap(), actual);
    }
    assert_eq!(ok("parse-type(\"map<\").value"), Value::None);
    assert_eq!(ok("count(parse-type(\"map<\").diagnostics)"), num(1.0));
    assert_eq!(ok("parse-type(\"map<\").diagnostics[0].file"), text(""));
    assert!(crate::syntax::parse_type("1 + 2").is_err());
    assert!(crate::syntax::parse_type("text extra").is_err());
}
