use super::*;
use crate::base::sha256::to_hex;
use crate::compile::tests::playground_package;
use crate::syntax::{parse_expr, parse_value};
use crate::value::ThingRef;

fn round_trip(value: &Value) -> Value {
    let blob = encode(value).unwrap();
    decode(blob.as_bytes()).unwrap_or_else(|| panic!("does not decode: {blob}"))
}

#[test]
fn addresses_hash_owner_name_key_and_chain() {
    assert_eq!(
        to_hex(&address("desen", "playground", "document", &[])),
        "477ab9574aafb8ab32dcccbf4871745bad53d86de5b30c533fb0baadd673b0bc"
    );
    assert_eq!(
        to_hex(&address("a", "b", "k", &["\"x\"".to_string(), "\"y\"".to_string()])),
        "ba7c36fdec9f28e9b29d8e8b34b6b755dca5f488bbb3393c0757d220c03a9cf1"
    );
}

#[test]
fn encodes_every_plain_kind() {
    let record: Record =
        [(Rc::from("b"), Value::Number(2.0)), (Rc::from("a"), Value::text("x\"\n"))].into_iter().collect();
    let value = Value::list(vec![
        Value::None,
        Value::Boolean(true),
        Value::Number(0.1),
        Value::Number(1e21),
        Value::symbol("select"),
        Value::path("geometry.size.width"),
        Value::Color(Color { r: 13, g: 153, b: 255, a: 255 }),
        Value::length(-16.0, 100.0).unwrap(),
        Value::flex(1.0).unwrap(),
        Value::duration(200.0).unwrap(),
        Value::angle(45.0).unwrap(),
        Value::record(record),
    ]);
    let blob = encode(&value).unwrap();
    assert_eq!(
        blob,
        "{\"desen\":1,\"v\":[null,true,0.1,1e+21,{\"s\":\"select\"},{\"p\":\"geometry.size.width\"},\
         {\"c\":\"#0D99FFFF\"},{\"l\":[-16,100]},{\"fr\":1},{\"d\":200},{\"a\":45},\
         {\"m\":[[\"b\",2],[\"a\",\"x\\\"\\n\"]]}]}"
    );
    assert_eq!(round_trip(&value), value);
}

#[test]
fn encodes_expr_nodes_as_op_maps() {
    let value = parse_expr("$count + 1").unwrap();
    assert_eq!(
        encode(&value).unwrap(),
        "{\"desen\":1,\"v\":{\"e\":{\"m\":[[\"op\",\"binary\"],[\"operator\",\"+\"],\
         [\"left\",{\"e\":{\"m\":[[\"op\",\"var\"],[\"name\",\"count\"]]}}],[\"right\",1]]}}}"
    );
    assert_eq!(round_trip(&value), value);
}

/// Every value written in the playground survives the encoding: actions,
/// declarations, repeats, matches, lambdas, text interpolation.
#[test]
fn every_playground_value_round_trips() {
    let package = playground_package();
    let mut count = 0;
    for tree in package.screens.values().chain(package.templates.values()) {
        for thing in &tree.things {
            let members = thing.properties.iter().map(|(_, m)| m).chain(thing.arguments.values());
            for member in members {
                assert_eq!(round_trip(&member.value), member.value);
                count += 1;
            }
        }
    }
    assert!(count > 100);
    for (key, source) in [
        ("state.local", "{ $a: list<text>? = [], $b = 2 }"),
        ("events.custom", "[assign: { value: any }, clear]"),
        (
            "interaction.pointer.click",
            "[toggle $open, increment $n by 2, each $xs as $x, $i do add $x to $ys]",
        ),
        (
            "interaction.pointer.click",
            "match ($a, $b) { (x, _): navigate s { id: 1 } replace, _: navigate back }",
        ),
        ("interaction.pointer.click", "[focus none, scroll @list to end animated, open url \"https://x\"]"),
    ] {
        let value = parse_value(key, source).unwrap();
        assert_eq!(round_trip(&value), value, "{source}");
    }
}

#[test]
fn rejects_what_it_cannot_decode_or_store() {
    assert_eq!(
        encode(&Value::Thing(ThingRef { index: 0, generation: 0 })),
        Err(Unstorable { kind: "thing" })
    );
    for bad in [
        "",
        "[]",
        "{\"desen\":2,\"v\":1}",
        "{\"desen\":1}",
        "{\"desen\":1,\"v\":{\"x\":1}}",
        "{\"desen\":1,\"v\":{\"s\":1}}",
        "{\"desen\":1,\"v\":{\"c\":\"#FFF\"}}",
        "{\"desen\":1,\"v\":{\"e\":{\"m\":[[\"op\",\"nope\"]]}}}",
        "{\"desen\":1,\"v\":{\"s\":\"a\",\"p\":\"b\"}}",
    ] {
        assert_eq!(decode(bad.as_bytes()), None, "{bad}");
    }
    assert_eq!(decode(b"{\"desen\":1,\"v\":\"e\\u0301\"}"), Some(Value::text("\u{e9}")), "text is NFC");
}

#[test]
fn times_decode_only_within_the_time_range() {
    let time = |text: &str| decode(format!("{{\"desen\":1,\"v\":{{\"t\":\"{text}\"}}}}").as_bytes());
    // The ends of the range (05 §2.1: ±8.64e15 ms).
    assert_eq!(time("+275760-09-13T00:00:00.000Z"), Some(Value::Time(8.64e15)));
    assert_eq!(time("-271821-04-20T00:00:00.000Z"), Some(Value::Time(-8.64e15)));
    for bad in [
        "+275760-09-13T00:00:00.001Z",
        "-271821-04-19T23:59:59.999Z",
        "+999999-01-01T00:00:00.000Z",
        "+99999999999999999999999999999999999-01-01T00:00:00.000Z",
        "-99999999999999999999999999999999999-01-01T00:00:00.000Z",
        "1970-01-01T00:00:01.170141183460469231731687303715884105727Z",
        "1970-01-01T00:00:00.1000Z",
    ] {
        assert_eq!(time(bad), None, "{bad}");
    }
}
