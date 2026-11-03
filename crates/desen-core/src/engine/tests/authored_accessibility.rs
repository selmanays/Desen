//! Authored accessibility through the existing Engine/Frame boundary.
use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply, default_environment};
use crate::value::Value;
use desen_frame::{
    AssistAction, AssistInput, Input, InputKind, KeyInput, KeyPhase, Launch, Load, Message, MessageBody,
    Modifiers, Request, SemanticsNode, TickOutput,
};

const ROOT: &str = "screens/access.dsn#access";
const CONTROL: &str = "screens/access.dsn#access/control";
const EDITOR: &str = "screens/access.dsn#access/editor";
const SOURCE: &str = r#"page access
thing access
  structure.screen: true
  geometry.size: 320
  state.local: { $label: text? = "Explicit", $word = "Initial", $busy = false, $text = "Editable", $calls = 0 }
  interaction.keyboard.key("l"): set $label = none
  interaction.keyboard.key("a"): set $word = "First"
  interaction.keyboard.key("d"): set $word = "Second"
  interaction.keyboard.key("b"): [set $busy = true, set $word = "Held first"]
  interaction.keyboard.key("c"): set $word = "Held second"
  interaction.keyboard.key("u"): set $busy = false

  thing caption
    content.text.value: "Related name"

  thing explanation
    content.text.value: "Actual explanation"

  thing panel
    accessibility.label: "Panel"
    geometry.size: 20

  thing owned
    accessibility.label: "Owned focusable"
    interaction.focus.focusable: true
    geometry.size: 20

  thing control
    geometry.size: 40
    accessibility.role: slider
    accessibility.label: $label
    accessibility.relations.labelled-by: @caption
    accessibility.relations.described-by: @explanation
    accessibility.relations.controls: @panel
    accessibility.relations.owns: [@owned]
    accessibility.value.now: 2
    accessibility.value.min: 1
    accessibility.value.max: 9
    accessibility.semantics.level: 3
    accessibility.semantics.position: 2
    accessibility.semantics.set-size: 7
    accessibility.semantics.shortcut: "mod+a"
    accessibility.semantics.language: en
    accessibility.actions.custom: [{ name: "archive", label: "Archive selected note" }]
    accessibility.actions.invoke: set $calls = $calls + 1
    state.derived: { $at = self.accessibility.focus }

  thing notice
    accessibility.role: status
    accessibility.live-region.atomic: true
    accessibility.state.busy: $busy
    thing words
      content.text.value: $word

  thing editor
    geometry.size: 80
    input.type: line
    input.value: $text
    accessibility.label: "Editor"

  thing secret
    geometry.size: 60
    input.type: line
    input.value: "Never expose this secret"
    input.secure-entry: true
    accessibility.label: "Password"
"#;

fn tick(engine: &mut Engine, time: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t: time, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    *out
}

fn open() -> (Engine, TickOutput) {
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/access\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: access\n"
                    .to_vec(),
        },
        Entry { path: "pages/access.dsn".into(), bytes: SOURCE.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load")
    };
    assert!(loaded.ok && loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: default_environment(),
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    });
    let first = tick(&mut engine, 3.0);
    (engine, first)
}

fn node(out: &TickOutput, id: &str) -> SemanticsNode {
    out.semantics
        .as_ref()
        .expect("actual semantics diff")
        .add
        .iter()
        .chain(&out.semantics.as_ref().unwrap().update)
        .find(|node| node.id == id)
        .unwrap_or_else(|| panic!("missing actual node {id}: {:?}", out.semantics))
        .clone()
}

fn key(engine: &mut Engine, time: f64, key: &str) {
    engine.send(Message {
        t: time,
        body: MessageBody::Input(Input {
            id: time as u64,
            kind: InputKind::Key(KeyInput {
                kind: KeyPhase::Down,
                key: key.into(),
                physical: format!("Key{}", key.to_uppercase()),
                clipboard: None,
                text: Some(key.into()),
                repeat: false,
                modifiers: Modifiers::default(),
            }),
        }),
    });
}

fn assist(engine: &mut Engine, time: f64, id: &str, action: AssistAction) {
    engine.send(Message {
        t: time,
        body: MessageBody::Input(Input {
            id: time as u64,
            kind: InputKind::Assist(AssistInput { node: id.into(), action }),
        }),
    });
}

#[test]
fn authored_relations_names_metadata_custom_actions_and_protection_cross_the_real_frame() {
    let (mut engine, first) = open();
    let control = node(&first, CONTROL);
    assert_eq!(control.name, "Explicit");
    assert_eq!(
        control.relations.iter().find(|(name, _)| name == "controls").map(|(_, ids)| ids.as_slice()),
        Some([format!("{ROOT}/panel")].as_slice()),
        "the actual authored relation must cross Core"
    );
    assert_eq!(control.description, "Actual explanation");
    for name in [
        "level",
        "position",
        "set-size",
        "orientation",
        "shortcut",
        "language",
        "value-now",
        "value-min",
        "value-max",
    ] {
        assert!(
            control.states.iter().any(|(key, _)| key == name),
            "missing native metadata {name}: {:?}",
            control.states
        );
    }
    assert!(
        format!("{control:?}").contains("Archive selected note"),
        "the real authored custom label must survive without a new-API test dependency"
    );
    let secret = node(&first, &format!("{ROOT}/secret"));
    assert!(secret.protected && secret.value.is_none());
    assert!(!format!("{secret:?}").contains("Never expose this secret"));
    key(&mut engine, 4.0, "l");
    let changed = tick(&mut engine, 5.0);
    assert_eq!(node(&changed, CONTROL).name, "Related name");
}

#[test]
fn authored_live_regions_keep_task_order_and_busy_atomic_changes() {
    let (mut engine, first) = open();
    assert!(first.semantics.as_ref().unwrap().announcements.is_empty(), "mount is silent");
    key(&mut engine, 4.0, "a");
    key(&mut engine, 5.0, "d");
    let changed = tick(&mut engine, 6.0);
    let notices: Vec<_> =
        changed.semantics.as_ref().unwrap().announcements.iter().map(|notice| notice.text.as_str()).collect();
    assert_eq!(
        notices,
        ["First", "Second"],
        "two real tasks must not collapse into one frame-only announcement"
    );
    key(&mut engine, 7.0, "b");
    key(&mut engine, 8.0, "c");
    let busy = tick(&mut engine, 9.0);
    assert!(busy.semantics.as_ref().is_none_or(|diff| diff.announcements.is_empty()));
    key(&mut engine, 10.0, "u");
    let released = tick(&mut engine, 11.0);
    let notices: Vec<_> = released
        .semantics
        .as_ref()
        .unwrap()
        .announcements
        .iter()
        .map(|notice| notice.text.as_str())
        .collect();
    assert_eq!(notices, ["Held second"]);
}

#[test]
fn assistive_cursor_reveal_keeps_keyboard_focus_and_custom_invocation_authority() {
    let (mut engine, _) = open();
    assist(&mut engine, 4.0, EDITOR, AssistAction::Focus);
    let focused = tick(&mut engine, 5.0);
    assert_eq!(focused.semantics.as_ref().unwrap().focus.as_deref(), Some(EDITOR));
    assert!(focused.requests.iter().any(|request| matches!(request, Request::TextInput(_))));
    assist(&mut engine, 6.0, CONTROL, AssistAction::ScrollIntoView);
    let revealed = tick(&mut engine, 7.0);
    assert_eq!(
        engine.state(CONTROL, "at"),
        Some(Value::Boolean(false)),
        "without a shell AT cursor report, reveal preserves the independent false readout"
    );
    assert!(
        revealed.semantics.as_ref().is_none_or(|diff| diff.focus.as_deref() == Some(EDITOR)),
        "reveal must not steal keyboard focus"
    );
    assist(&mut engine, 8.0, CONTROL, AssistAction::Invoke("archive".into()));
    tick(&mut engine, 9.0);
    assert_eq!(engine.state(ROOT, "calls"), Some(Value::Number(1.0)));
    assist(&mut engine, 10.0, CONTROL, AssistAction::Invoke("not-offered".into()));
    tick(&mut engine, 11.0);
    assert_eq!(
        engine.state(ROOT, "calls"),
        Some(Value::Number(1.0)),
        "unoffered custom actions are not authority"
    );
}

#[test]
fn authored_each_set_metadata_never_requires_an_index_alias_or_cache_cell() {
    let source = r#"page access
thing access
  structure.screen: true
  geometry.size: 320
  layout.flow: vertical
  state.local: { $rows: list<text> = ["A", "B", "C"] }
  interaction.keyboard.key("r"): set $rows = reverse($rows)

  thing row
    structure.each: $rows as $entry
    geometry.size: 20
    accessibility.role: listitem
    accessibility.label: $entry
"#;
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: b"desen 1\n\npackage test/each-semantics\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: access\n".to_vec() },
        Entry { path: "pages/access.dsn".into(), bytes: source.as_bytes().to_vec() },
    ]).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("actual Load reply")
    };
    assert!(loaded.ok && loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: default_environment(),
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    });
    fn actual_item(out: &TickOutput, name: &str) -> SemanticsNode {
        let diff = out.semantics.as_ref().expect("actual Core semantics diff");
        diff.add
            .iter()
            .chain(&diff.update)
            .find(|node| node.name == name)
            .unwrap_or_else(|| panic!("missing actual authored item {name}: {diff:?}"))
            .clone()
    }
    fn state<'a>(node: &'a SemanticsNode, key: &str) -> Option<&'a str> {
        node.states.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str())
    }
    let first = tick(&mut engine, 3.0);
    let a = actual_item(&first, "A");
    let c = actual_item(&first, "C");
    for (name, position) in [("A", "1"), ("B", "2"), ("C", "3")] {
        let item = actual_item(&first, name);
        assert_eq!(
            state(&item, "position"),
            Some(position),
            "A3 derives actual each position even when the author declares NO index alias"
        );
        assert_eq!(state(&item, "set-size"), Some("3"));
    }
    key(&mut engine, 4.0, "r");
    let moved = tick(&mut engine, 5.0);
    let moved_a = actual_item(&moved, "A");
    let moved_c = actual_item(&moved, "C");
    assert_eq!(moved_a.id, a.id, "keyed identity survives actual source reorder");
    assert_eq!(moved_c.id, c.id);
    assert_eq!(state(&moved_a, "position"), Some("3"));
    assert_eq!(state(&moved_c, "position"), Some("1"));
    assert_eq!(state(&moved_a, "set-size"), Some("3"));
    assert_eq!(state(&moved_c, "set-size"), Some("3"));
}
