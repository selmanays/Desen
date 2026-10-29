//! General focus requests, mounted scopes and their keyboard behavior.

use super::*;

fn scoped() -> Rc<RefCell<Fake>> {
    let mut fake = Fake::default();
    fake.add(
        1,
        None,
        &[
            ("geometry.size.width", n(300.0)),
            ("geometry.size.height", n(300.0)),
            ("layout.flow", sym("vertical")),
            ("appearance.fill.color", hex(0xFFFFFF)),
        ],
    );
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(30.0)),
            ("geometry.size.height", n(30.0)),
            ("interaction.focus.focusable", Value::Boolean(true)),
        ],
    );
    fake.add(
        3,
        Some(1),
        &[
            ("layout.flow", sym("vertical")),
            ("interaction.focus.focus-scope.navigation", sym("vertical-arrows")),
        ],
    );
    for id in [4, 5] {
        fake.add(
            id,
            Some(3),
            &[
                ("geometry.size.width", n(30.0)),
                ("geometry.size.height", n(30.0)),
                ("interaction.focus.focusable", Value::Boolean(true)),
            ],
        );
    }
    fake.add(
        6,
        Some(1),
        &[
            ("geometry.size.width", n(30.0)),
            ("geometry.size.height", n(30.0)),
            ("interaction.focus.focusable", Value::Boolean(true)),
        ],
    );
    Rc::new(RefCell::new(fake))
}

fn press_key(engine: &mut Engine, id: u64, name: &str, shift: bool) -> TickOutput {
    engine.send(key(id as f64 + 3.0, id, name, shift));
    tick(engine, id as f64 + 3.5)
}

fn type_key(engine: &mut Engine, t: f64, id: u64, text: &str) -> TickOutput {
    let mut message = key(t, id, text, false);
    let MessageBody::Input(Input { kind: InputKind::Key(input), .. }) = &mut message.body else {
        unreachable!();
    };
    input.text = Some(text.into());
    engine.send(message);
    tick(engine, t + 0.5)
}

#[test]
fn unchanged_focus_facts_need_no_second_tree_observation() {
    let fake = scoped();
    {
        let mut fake = fake.borrow_mut();
        fake.set(2, "interaction.focus.autofocus", Value::Boolean(true));
        fake.set(3, "interaction.focus.autofocus", Value::Boolean(true));
        fake.set(3, "interaction.focus.focus-scope.trap", Value::Boolean(true));
        fake.set(3, "existence.visible", Value::Boolean(false));
    }
    input::take_focus_observation_work();
    let (mut engine, _) = started(&fake, 300.0, 300.0);
    assert_eq!(engine.focused(), Some(2));
    assert_eq!(input::take_focus_observation_work(), 6);
    for (index, color) in [0x224466, 0x335577, 0x446688].into_iter().enumerate() {
        fake.borrow_mut().set(1, "appearance.fill.color", hex(color));
        engine.dirty = true;
        tick(&mut engine, 3.0 + index as f64);
    }
    assert_eq!(input::take_focus_observation_work(), 0, "unrelated scene reads do not rebuild focus maps");
    fake.borrow_mut().set(3, "existence.visible", Value::Boolean(true));
    engine.dirty = true;
    tick(&mut engine, 6.0);
    assert_eq!(engine.focused(), Some(4), "showing the scope still applies autofocus");
    assert_eq!(input::take_focus_observation_work(), 6);
    fake.borrow_mut().set(3, "existence.visible", Value::Boolean(false));
    engine.dirty = true;
    tick(&mut engine, 7.0);
    assert_eq!(engine.focused(), Some(2), "closure still restores the previous holder");
    assert_eq!(input::take_focus_observation_work(), 6);
}

#[test]
fn typeahead_cycles_resets_and_normalizes_unicode_names() {
    let fake = scoped();
    {
        let mut fake = fake.borrow_mut();
        fake.set(3, "interaction.focus.autofocus", Value::Boolean(true));
        fake.set(3, "interaction.focus.focus-scope.typeahead", Value::Boolean(true));
        fake.set(4, "accessibility.label", text("  Σigma"));
        fake.set(5, "accessibility.label", text("Σilver"));
        fake.add(
            7,
            Some(3),
            &[("interaction.focus.focusable", Value::Boolean(true)), ("accessibility.label", text("Éclair"))],
        );
    }
    let (mut engine, _) = started(&fake, 300.0, 300.0);
    assert_eq!(engine.focused(), Some(4));
    assert!(type_key(&mut engine, 10.0, 1, "ς").inputs[0].consumed);
    assert_eq!(engine.focused(), Some(5), "simple folding equates final sigma with sigma");
    type_key(&mut engine, 20.0, 2, "ς");
    assert_eq!(engine.focused(), Some(4), "repeated graphemes cycle matching members");
    type_key(&mut engine, 600.0, 3, "e\u{301}");
    assert_eq!(engine.focused(), Some(7), "the idle buffer resets, and NFC equates decomposed names");
    type_key(&mut engine, 610.0, 4, "c");
    assert_eq!(engine.focused(), Some(7), "multi-grapheme search starts at its current member");
    type_key(&mut engine, 620.0, 5, "z");
    assert_eq!(engine.focused(), Some(7), "a missing match keeps focus and the buffer");
}

#[test]
fn a_scope_closing_after_a_backdrop_clears_focus_restores_the_last_holder() {
    let fake = scoped();
    {
        let mut fake = fake.borrow_mut();
        fake.set(2, "interaction.focus.autofocus", Value::Boolean(true));
        fake.set(3, "existence.visible", Value::Boolean(false));
        fake.set(3, "interaction.focus.autofocus", Value::Boolean(true));
        fake.set(3, "interaction.focus.focus-scope.trap", Value::Boolean(true));
    }
    let (mut engine, _) = started(&fake, 300.0, 300.0);
    fake.borrow_mut().set(3, "existence.visible", Value::Boolean(true));
    engine.dirty = true;
    tick(&mut engine, 4.0);
    assert_eq!(engine.focused(), Some(4));
    engine.send(press(5.0, 1, PointerPhase::Down, 250.0, 280.0));
    tick(&mut engine, 5.5);
    assert_eq!(engine.focused(), None, "the non-focusable root clears focus before closure");
    fake.borrow_mut().set(3, "existence.visible", Value::Boolean(false));
    engine.dirty = true;
    tick(&mut engine, 6.0);
    assert_eq!(engine.focused(), Some(2), "closure restores even after the backdrop cleared focus");
}

#[test]
fn scopes_roving_tab_arrows_and_entry_use_resolved_leaves() {
    let fake = scoped();
    fake.borrow_mut().set(3, "interaction.focus.focus-scope.entry", sym("last"));
    let (mut engine, _) = started(&fake, 300.0, 300.0);
    press_key(&mut engine, 1, "Tab", false);
    assert_eq!(engine.focused(), Some(2));
    press_key(&mut engine, 2, "Tab", false);
    assert_eq!(engine.focused(), Some(5), "roving scope enters through its last member");
    press_key(&mut engine, 3, "ArrowUp", false);
    assert_eq!(engine.focused(), Some(4));
    assert!(
        press_key(&mut engine, 4, "ArrowUp", false).inputs[0].consumed,
        "a scope consumes its boundary key"
    );
    press_key(&mut engine, 5, "Tab", false);
    assert_eq!(engine.focused(), Some(6), "Tab leaves the complete roving subtree");
    fake.borrow_mut().set(3, "interaction.focus.focus-scope.entry", sym("last-focused"));
    engine.dirty = true;
    tick(&mut engine, 9.0);
    press_key(&mut engine, 6, "Tab", true);
    assert_eq!(engine.focused(), Some(4), "entry remembers the member reached by an arrow");
    fake.borrow_mut().set(3, "interaction.focus.focus-scope.trap", Value::Boolean(true));
    engine.dirty = true;
    tick(&mut engine, 10.0);
    press_key(&mut engine, 7, "Tab", true);
    assert_eq!(engine.focused(), Some(5), "the trap cycles through its subtree");
}

#[test]
fn autofocus_runs_on_mount_and_visibility_then_restores_previous_focus() {
    let fake = scoped();
    {
        let mut fake = fake.borrow_mut();
        fake.set(2, "interaction.focus.autofocus", Value::Boolean(true));
        fake.set(3, "existence.visible", Value::Boolean(false));
        fake.set(3, "interaction.focus.autofocus", Value::Boolean(true));
        fake.set(3, "interaction.focus.focus-scope.entry", sym("last"));
        fake.set(3, "interaction.focus.focus-scope.trap", Value::Boolean(true));
    }
    let (mut engine, _) = started(&fake, 300.0, 300.0);
    assert_eq!(engine.focused(), Some(2), "a mounted autofocus thing receives focus");
    fake.borrow_mut().set(3, "existence.visible", Value::Boolean(true));
    engine.dirty = true;
    let out = tick(&mut engine, 4.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.focused(), Some(5), "a newly visible scope resolves its entry");
    fake.borrow_mut().set(3, "existence.visible", Value::Boolean(false));
    engine.dirty = true;
    tick(&mut engine, 5.0);
    assert_eq!(engine.focused(), Some(2), "scope closure restores its previous holder in the same frame");
    fake.borrow_mut().set(3, "existence.visible", Value::Boolean(true));
    engine.dirty = true;
    tick(&mut engine, 6.0);
    assert_eq!(engine.focused(), Some(5));
    for id in [3, 4, 5] {
        fake.borrow_mut().remove(id);
    }
    engine.dirty = true;
    tick(&mut engine, 7.0);
    assert_eq!(engine.focused(), Some(2), "unmount retains the closed scope's restoration memory");
}

#[test]
fn focus_actions_run_after_autofocus_and_bound_focus_and_clear_explicitly() {
    let app = "thing app\n  geometry.size: 300\n  state.local: { $focused = true }\n  lifecycle.mount: focus @chosen\n  interaction.keyboard.key(\"Escape\"): focus none\n\n  thing automatic\n    input.type: line\n    interaction.focus.autofocus: true\n\n  thing bound\n    input.type: line\n    interaction.focus.focused: $focused\n\n  thing chosen\n    input.type: line\n";
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/chosen"));
    press_key(&mut engine, 1, "Escape", false);
    assert_eq!(engine.focused(), None, "only an explicit focus none clears focus");
    tick(&mut engine, 5.0);
    assert_eq!(engine.focused(), None, "unchanged autofocus and bind sources do not take focus again");
}

#[test]
fn focus_actions_resolve_scope_entry_and_leave_failed_requests_unchanged() {
    let app = "thing app\n  geometry.size: 300\n  lifecycle.mount: focus @group\n  interaction.keyboard.key(\"F1\"): focus @empty\n\n  thing group\n    interaction.focus.focus-scope.entry: last\n\n    thing first\n      input.type: line\n\n    thing last\n      input.type: line\n\n  thing empty\n    geometry.size: 30\n";
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    let last = engine.find("screens/app.dsn#app/group/last");
    assert_eq!(engine.focused(), last);
    let out = press_key(&mut engine, 1, "F1", false);
    assert!(out.diagnostics.iter().any(|d| d.code == "R7104"));
    assert_eq!(engine.focused(), last, "a failed search keeps its prior focus");
}

#[test]
fn explicit_scope_restore_resolves_a_thing_reference_after_hiding() {
    let app = "thing app\n  geometry.size: 300\n  state.local: { $open = true }\n  interaction.keyboard.key(\"Escape\"): set $open = false\n\n  thing target\n    input.type: line\n\n  thing group\n    existence.visible: $open\n    interaction.focus.autofocus: true\n    interaction.focus.focus-scope.trap: true\n    interaction.focus.focus-scope.restore: @target\n\n    thing field\n      input.type: line\n";
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/group/field"));
    press_key(&mut engine, 1, "Escape", false);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/target"));
}

#[test]
fn focus_freezes_arguments_then_resolves_targets_mounted_later_in_the_task() {
    let app = "thing app\n  geometry.size: 300\n  state.local: { $open = false, $path = \"first\" }\n  interaction.keyboard.key(\"F1\"): [focus @field, set $open = true]\n  interaction.keyboard.key(\"F2\"): [focus @{$path}, set $path = \"second\"]\n  interaction.keyboard.key(\"F3\"): focus @{none}\n\n  thing field\n    existence.mounted: $open\n    input.type: line\n\n  thing first\n    identity.id: \"first\"\n    input.type: line\n\n  thing second\n    identity.id: \"second\"\n    input.type: line\n";
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    assert_eq!(engine.focused(), None);
    let out = press_key(&mut engine, 1, "F1", false);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(
        engine.focused(),
        engine.find("screens/app.dsn#app/field"),
        "the target is resolved after mounting"
    );
    press_key(&mut engine, 2, "F2", false);
    let first = engine.find("screens/app.dsn#app/first").expect("the first input is listed");
    assert_eq!(
        engine.focused(),
        Some(first),
        "the identity expression keeps its value from before the following write"
    );
    let out = press_key(&mut engine, 3, "F3", false);
    assert!(out.diagnostics.iter().any(|diagnostic| diagnostic.code == "R7104"));
    assert_eq!(engine.focused(), Some(first), "a missing expression never clears focus");
}

#[test]
fn a_rolled_back_focus_request_does_not_move_focus() {
    let app = "thing app\n  geometry.size: 300\n  state.local: { $zero = 0, $n = 0 }\n  interaction.keyboard.key(\"F1\"): [focus @first, set $n = 1 / $zero]\n\n  thing first\n    input.type: line\n\n  thing second\n    input.type: line\n    interaction.focus.autofocus: true\n";
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    let second = engine.find("screens/app.dsn#app/second");
    assert_eq!(engine.focused(), second);
    let out = press_key(&mut engine, 1, "F1", false);
    assert!(!out.diagnostics.is_empty(), "division by zero rolls back the handler");
    assert_eq!(engine.focused(), second);
}

#[test]
fn modifier_only_keys_keep_the_modality_of_later_layout_focus() {
    let fake = scoped();
    {
        let mut fake = fake.borrow_mut();
        fake.set(2, "interaction.focus.autofocus", Value::Boolean(true));
        fake.set(2, "existence.visible", Value::Boolean(false));
    }
    let (mut engine, _) = started(&fake, 300.0, 300.0);
    assert_eq!(engine.focused(), None);
    press_key(&mut engine, 1, "Shift", false);
    fake.borrow_mut().set(2, "existence.visible", Value::Boolean(true));
    engine.dirty = true;
    tick(&mut engine, 6.0);
    assert_eq!(engine.focused(), Some(2));
    assert!(
        !engine.input.focus.focus_visible(false),
        "a modifier-only key leaves responsive modality pointer"
    );
}

#[test]
fn focusing_the_same_target_reveals_it_in_the_request_layout() {
    let app = "thing app\n  geometry.size.width: 200\n  geometry.size.height: 100\n  layout.flow: vertical\n  scroll.scrollable: true\n  scroll.axis: vertical\n  scroll.offset: $offset\n  state.local: { $offset: desen::Point = { x: 0, y: 0 } }\n  interaction.keyboard.key(\"F1\"): focus @field\n  interaction.keyboard.key(\"F2\"): set $offset = { x: 0, y: 0 }\n\n  thing spacer\n    geometry.size.width: 100\n    geometry.size.height: 200\n\n  thing field\n    geometry.size.width: 100\n    geometry.size.height: 20\n    interaction.focus.focusable: true\n    interaction.focus.autofocus: true\n    accessibility.label: \"Field\"\n";
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    let field = engine.find("screens/app.dsn#app/field").unwrap();
    assert_eq!(engine.focused(), Some(field));
    press_key(&mut engine, 1, "F2", false);
    assert_eq!(engine.bounds(field).unwrap().y, 200.0);
    let out = press_key(&mut engine, 2, "F1", false);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.focused(), Some(field));
    let bounds = engine.bounds(field).unwrap();
    assert!(bounds.y >= 0.0 && bounds.y + bounds.height <= 100.0, "revealed in this frame: {bounds:?}");
}

#[test]
fn failed_focus_requests_keep_their_origin_and_report_once() {
    let app = "thing app\n  geometry.size: 200\n  interaction.keyboard.key(\"F1\"): [focus @empty, focus @empty]\n\n  thing empty\n    geometry.size: 20\n";
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    let out = press_key(&mut engine, 1, "F1", false);
    let failures: Vec<_> = out.diagnostics.iter().filter(|diagnostic| diagnostic.code == "R7104").collect();
    assert_eq!(failures.len(), 1, "the same origin reports once in its layout task");
    let failure = failures[0];
    assert!(failure.subject.as_deref().is_some_and(|identity| identity.starts_with("screens/app.dsn#app")));
}

#[test]
fn controlled_focus_changes_use_the_cached_facts() {
    let app = "thing app\n  geometry.size: 200\n  state.local: { $focused = false }\n  interaction.keyboard.key(\"F1\"): set $focused = true\n  interaction.keyboard.key(\"F2\"): set $focused = false\n\n  thing field\n    input.type: line\n    interaction.focus.focused: $focused\n";
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    let field = engine.find("screens/app.dsn#app/field").unwrap();
    assert_eq!(engine.focused(), None);
    press_key(&mut engine, 1, "F1", false);
    assert_eq!(engine.focused(), Some(field));
    press_key(&mut engine, 2, "F2", false);
    assert_eq!(engine.focused(), None);
}

#[test]
fn layout_sync_precedes_the_autofocus_write() {
    let mut fake = Fake::default();
    fake.add(
        1,
        None,
        &[
            ("geometry.size.width", n(200.0)),
            ("geometry.size.height", n(100.0)),
            ("layout.flow", sym("vertical")),
            ("scroll.scrollable", Value::Boolean(true)),
            ("scroll.axis", sym("vertical")),
            ("scroll.offset", pipeline::point_value(0.0, 999.0)),
        ],
    );
    fake.add(2, Some(1), &[("geometry.size.width", n(100.0)), ("geometry.size.height", n(200.0))]);
    fake.add(
        3,
        Some(1),
        &[
            ("geometry.size.width", n(100.0)),
            ("geometry.size.height", n(20.0)),
            ("interaction.focus.focusable", Value::Boolean(true)),
            ("interaction.focus.autofocus", Value::Boolean(true)),
        ],
    );
    let fake = Rc::new(RefCell::new(fake));
    let live = Live::new(&fake);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let recorded = seen.clone();
    live.watch(
        3,
        "interaction.focus.focused",
        Box::new(move |fake, value| {
            if *value == Value::Boolean(true) {
                recorded.borrow_mut().push(fake.leaf(1, "scroll.offset"));
            }
        }),
    );
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 200.0, 100.0));
    tick(&mut engine, 2.0);
    assert_eq!(engine.focused(), Some(3));
    assert_eq!(
        *seen.borrow(),
        [Some(pipeline::point_value(0.0, 120.0))],
        "focus sees the clamped sync value"
    );
}

#[test]
fn typeahead_uses_semantics_name_precedence_and_visible_text() {
    let fake = scoped();
    {
        let mut fake = fake.borrow_mut();
        fake.set(3, "interaction.focus.autofocus", Value::Boolean(true));
        fake.set(3, "interaction.focus.focus-scope.typeahead", Value::Boolean(true));
        fake.set(4, "accessibility.label", text("Start"));
        fake.set(5, "accessibility.role", sym("option"));
        fake.add(
            7,
            Some(5),
            &[
                ("accessibility.semantics.hidden", Value::Boolean(true)),
                ("content.text.value", text("Apple")),
            ],
        );
        fake.add(8, Some(5), &[("content.text.value", text("Banana"))]);
        fake.add(
            9,
            Some(3),
            &[
                ("interaction.focus.focusable", Value::Boolean(true)),
                ("input.type", sym("line")),
                ("input.editable", Value::Boolean(false)),
                ("input.value", text("Cherry")),
                ("input.placeholder", text("Date")),
            ],
        );
    }
    let (mut engine, _) = started(&fake, 300.0, 300.0);
    assert_eq!(engine.focused(), Some(4));
    type_key(&mut engine, 10.0, 1, "b");
    assert_eq!(engine.focused(), Some(5), "hidden descendants do not name their ancestor");
    type_key(&mut engine, 600.0, 2, "c");
    assert_eq!(engine.focused(), Some(9), "a static input's own name wins before its placeholder");
}

#[test]
fn an_unmounted_scope_restores_the_target_written_in_its_closing_task() {
    let app = r#"thing app
  geometry.size: 300
  structure.screen: true
  state.local: { $open = true, $useB = false }
  interaction.keyboard.key("F1"): [set $open = false, set $useB = true]

  thing a
    geometry.size: 20
    interaction.focus.focusable: true
    accessibility.label: "A"
  thing b
    geometry.size: 20
    interaction.focus.focusable: true
    accessibility.label: "B"
  thing group
    existence.mounted: $open
    interaction.focus.autofocus: true
    interaction.focus.focus-scope.trap: true
    interaction.focus.focus-scope.restore: $useB ? @b : @a
    thing field
      geometry.size: 20
      input.type: line
"#;
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/group/field"));
    let out = press_key(&mut engine, 1, "F1", false);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(
        engine.focused(),
        engine.find("screens/app.dsn#app/b"),
        "fd8497 restores old frame target a instead of current source b"
    );
}

#[test]
fn the_outermost_closing_scope_uses_its_fresh_restore_ahead_of_the_inner_scope() {
    let app = r#"thing app
  geometry.size: 300
  structure.screen: true
  state.local: { $open = true, $useB = false }
  interaction.keyboard.key("F1"): [set $useB = true, set $open = false]
  thing a
    geometry.size: 20
    interaction.focus.focusable: true
    accessibility.label: "A"
  thing b
    geometry.size: 20
    interaction.focus.focusable: true
    accessibility.label: "B"
  thing outer
    existence.mounted: $open
    interaction.focus.autofocus: true
    interaction.focus.focus-scope.trap: true
    interaction.focus.focus-scope.restore: $useB ? @b : @a
    thing inner
      interaction.focus.focus-scope.trap: true
      interaction.focus.focus-scope.restore: @a
      thing field
        geometry.size: 20
        input.type: line
      interaction.focus.autofocus: true
"#;
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/outer/inner/field"));
    let out = press_key(&mut engine, 1, "F1", false);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(
        engine.focused(),
        engine.find("screens/app.dsn#app/b"),
        "a fresh outer restore precedes the inner snapshot"
    );
}

#[test]
fn a_skip_written_at_unmount_uses_the_real_focusable_parent_instead_of_previous() {
    let app = r#"thing app
  geometry.size: 300
  structure.screen: true
  interaction.focus.focusable: true
  accessibility.label: "App"
  state.local: { $open = true, $skip = false }
  interaction.keyboard.key("F2"): focus @field
  interaction.keyboard.key("F1"): [set $skip = true, set $open = false]
  thing outside
    geometry.size: 20
    interaction.focus.focusable: true
    accessibility.label: "Outside"
    interaction.focus.autofocus: true
  thing group
    existence.mounted: $open
    interaction.focus.focus-scope.trap: true
    interaction.focus.focus-scope.restore: $skip ? skip : previous
    thing field
      geometry.size: 20
      input.type: line
"#;
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/outside"));
    press_key(&mut engine, 1, "F2", false);
    assert_eq!(engine.focused(), engine.find("screens/app.dsn#app/group/field"));
    let out = press_key(&mut engine, 2, "F1", false);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(
        engine.focused(),
        engine.find("screens/app.dsn#app"),
        "fresh skip bypasses the old previous target"
    );
}
