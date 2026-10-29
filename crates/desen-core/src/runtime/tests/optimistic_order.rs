//! The pre-fix behavior is packet10; original Git BASE stops at source admission.
use super::*;

#[test]
fn optimistic_whole_map_write_keeps_a_new_authored_entry_order() {
    let source = "thing s\n  content.text.value: format-json($snapshot.value)\n  data.binding: { $snapshot = snapshot() }\n  interaction.pointer.click: set $snapshot.value = { a: 1, b: 2 }\n  interaction.pointer.double-click: set $snapshot.value = { b: 2, a: 1 }\n";
    let package =
        package("s", &[("screens/s.dsn", source), ("contract.dsn", "data snapshot(): map<number>\n")]);
    assert!(crate::compile::Program::unimplemented(&package).is_empty(), "source capability admission");
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_bindings(&package, Some(br#"{"desen":1,"package":"test/app","api":"https://api.example.test","data":{"snapshot":{"get":"/snapshot"}}}"#));
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1000.0));
    let mut h = Harness { rt, host, launched, time: 1000.0 };
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    assert_eq!(h.leaf(s, "content.text.value"), Value::text(r#"{"a":1,"b":2}"#));
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(
        h.leaf(s, "content.text.value"),
        Value::text(r#"{"b":2,"a":1}"#),
        "deep map equality cannot substitute the older authored order"
    );
    assert!(h.diagnostics().is_empty());
}
