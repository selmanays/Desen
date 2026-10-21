use super::compile::playground_package;
use desen_core::runtime::persist::{decode, encode};
use desen_core::value::Value;
fn round_trip(value: &Value) -> Value {
    let blob = encode(value).unwrap();
    decode(blob.as_bytes()).unwrap_or_else(|| panic!("does not decode: {blob}"))
}

#[test]
fn every_playground_value_round_trips() {
    let package = playground_package();
    let mut count = 0;
    for (_, tree) in package.source_trees() {
        for thing in &tree.things {
            let members = thing.properties.iter().map(|(_, m)| m).chain(thing.arguments.values());
            for member in members {
                assert_eq!(round_trip(&member.value), member.value);
                count += 1;
            }
        }
    }
    assert!(count > 100);
}
