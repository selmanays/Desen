//! Explicit event filters and invalid-key safety (06 §3.2, 08 §11.1).

use super::*;
use crate::check::check_package;
use crate::compile::Program;
use crate::runtime::dispatch::Event;

#[test]
fn pointer_press_requires_an_authored_filter() {
    let package = super::package(
        "s",
        &[("screens/s.dsn", "thing s\n  state.local: { $n = 0 }\n  interaction.pointer.press: set $n = 1\n")],
    );
    let diagnostics = check_package(&package);
    assert!(diagnostics.iter().any(|d| d.code == "D2701"), "{diagnostics:?}");
}

#[test]
fn invalid_filter_keys_cannot_run_but_explicit_primary_can() {
    let package = super::package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $n = 0 }\n  \
             interaction.pointer.press: increment $n\n  \
             interaction.pointer.press(primary, secondary): increment $n\n  \
             events.capture.interaction.pointer.press: increment $n\n  \
             interaction.keyboard.key(none, none): increment $n\n  \
             interaction.pointer.press(primary): increment $n\n",
        )],
    );
    let program = Program::for_canvas(&package, &[]);
    let root = program.def(program.entry.unwrap()).unwrap();
    assert_eq!(root.layer.handlers.len(), 1, "{:?}", root.layer.handlers);
    let mut h = Harness::launch(&package);
    let root = h.find("screens/s.dsn#s");
    for button in ["secondary", "middle", "back", "forward", "primary"] {
        let event = Event::Ontology {
            path: "interaction.pointer.press",
            filters: vec![(Rc::from("button"), Value::symbol(button))],
        };
        h.rt.dispatch_event(
            &mut *h.host,
            TaskKind::Input { activation: true },
            h.time,
            root,
            &event,
            &Payload::none(),
        );
        assert_eq!(h.state(root, "n"), Value::Number(if button == "primary" { 1.0 } else { 0.0 }));
    }
    let package = super::package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $n = 0 }\n  interaction.pointer.press(none): increment $n\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let root = h.find("screens/s.dsn#s");
    for button in ["primary", "secondary"] {
        h.rt.dispatch_event(
            &mut *h.host,
            TaskKind::Input { activation: true },
            h.time,
            root,
            &Event::Ontology {
                path: "interaction.pointer.press",
                filters: vec![(Rc::from("button"), Value::symbol(button))],
            },
            &Payload::none(),
        );
    }
    assert_eq!(h.state(root, "n"), Value::Number(2.0));
}

#[test]
fn a_concrete_filter_does_not_match_an_event_without_its_value() {
    let package = super::package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $n = 0 }\n  interaction.pointer.press(primary): set $n = 1\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let root = h.find("screens/s.dsn#s");
    h.fire(root, "interaction.pointer.press", Payload::none());
    assert_eq!(h.state(root, "n"), Value::Number(0.0));
}
