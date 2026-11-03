//! Authoritative A1 hidden-subtree and 09 §5.9 focus invariants.
use super::*;

fn open(source: &str) -> (Engine, TickOutput) {
    let manifest =
        "desen 1\n\npackage test/accessibility\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let package =
        crate::compile::tests::package_of(&[("package.dsn", manifest), ("screens/app.dsn", source)]);
    let errors: Vec<_> =
        crate::check::check_package(&package).into_iter().filter(Diagnostic::is_error).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let first = tick(&mut engine, 2.0);
    (engine, first)
}

#[test]
fn a_modal_hidden_by_itself_or_an_ancestor_never_hides_outside_nodes() {
    for (hidden, ancestor_hidden) in [(true, false), (false, true)] {
        let source = format!(
            r#"thing app
  geometry.size: 300
  state.local: {{ $hidden = {hidden}, $ancestor = {ancestor_hidden} }}
  interaction.keyboard.key("F2"): [set $hidden = false, set $ancestor = false]
  interaction.keyboard.key("F3"): set $hidden = true

  thing outside
    geometry.size: 20
    accessibility.label: "Outside"
    interaction.focus.focusable: true

  thing wrapper
    geometry.size: 80
    accessibility.semantics.hidden: $ancestor
    thing modal
      geometry.size: 40
      accessibility.label: "Dialog"
      accessibility.semantics.modal: true
      accessibility.semantics.hidden: $hidden
"#
        );
        let (mut engine, first) = open(&source);
        let outside = "screens/app.dsn#app/outside";
        assert!(
            first.semantics.as_ref().is_some_and(|diff| diff.add.iter().any(|n| n.id == outside)),
            "a hidden modal cannot suppress the actual outside semantics node: {:?}",
            first.semantics
        );
        engine.send(key(3.0, 1, "F2", false));
        let active = tick(&mut engine, 3.5);
        assert!(
            active.semantics.as_ref().is_some_and(|diff| { diff.add.iter().any(|n| n.name == "Dialog") })
        );
        engine.send(key(4.0, 2, "F3", false));
        let hidden_again = tick(&mut engine, 4.5);
        assert!(
            hidden_again.semantics.as_ref().is_some_and(|diff| { diff.add.iter().any(|n| n.id == outside) }),
            "hiding an active modal restores outside nodes: {:?}",
            hidden_again.semantics
        );
    }
}

#[test]
fn an_announcement_only_diff_keeps_the_actual_keyboard_focus() {
    let (mut engine, _) = open(
        r#"thing app
  geometry.size: 300
  state.local: { $word = "Initial", $text = "Editable" }
  interaction.keyboard.key("F2"): set $word = "First"
  interaction.keyboard.key("F3"): set $word = "Initial"

  thing editor
    geometry.size: 40
    input.type: line
    input.value: $text
    accessibility.label: "Editor"

  thing notice
    accessibility.role: status
    accessibility.live-region.atomic: true
    thing words
      content.text.value: $word
"#,
    );
    let editor = "screens/app.dsn#app/editor";
    engine.send(Message {
        t: 3.0,
        body: MessageBody::Input(Input {
            id: 1,
            kind: InputKind::Assist(desen_frame::AssistInput {
                node: editor.into(),
                action: desen_frame::AssistAction::Focus,
            }),
        }),
    });
    let focused = tick(&mut engine, 3.5);
    assert_eq!(focused.semantics.as_ref().unwrap().focus.as_deref(), Some(editor));
    engine.send(key(4.0, 2, "F2", false));
    engine.send(key(5.0, 3, "F3", false));
    let changed = tick(&mut engine, 6.0);
    let diff = changed.semantics.expect("actual task-ordered announcements");
    assert!(diff.add.is_empty() && diff.update.is_empty() && diff.remove.is_empty());
    assert_eq!(diff.announcements.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["First", "Initial"]);
    assert_eq!(
        diff.focus.as_deref(),
        Some(editor),
        "every semantics diff must carry the current keyboard focus"
    );
}
