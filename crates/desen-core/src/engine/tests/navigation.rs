use super::*;
use crate::base::archive::{Archive, Entry};

const MANIFEST: &str =
    "desen 1\n\npackage test/navigation\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const HOME: &str = "page home\n\nthing home\n  geometry.size: 200\n  navigation.route: \"/\"\n  navigation.transition: instant\n  state.local: { $hits = 0 }\n  structure.screen: true\n\n  thing label\n    content.text.value: \"Home\"\n";
const DETAIL: &str = "page detail\n\nthing detail\n  geometry.size: 200\n  navigation.route: \"/items/:id\"\n  navigation.transition: instant\n  state.derived: { $given = { id: $id, count: $count, enabled: $enabled, mode: $mode }, $stack = self.navigation.history, $current = self.navigation.current }\n  structure.screen: true\n  structure.parameters: { $id: text, $count: number = 0, $enabled: boolean = false, $mode: one | two = one }\n\n  thing label\n    content.text.value: $id\n";

fn routed(files: &[(&str, &str)], url: Option<&str>) -> (Engine, TickOutput) {
    let (engine, out) = routed_report(files, url);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    (engine, out)
}

fn routed_report(files: &[(&str, &str)], url: Option<&str>) -> (Engine, TickOutput) {
    let archive = Archive::from_entries(
        std::iter::once(("package.dsn", MANIFEST))
            .chain(files.iter().copied())
            .map(|(path, text)| Entry { path: path.into(), bytes: text.as_bytes().to_vec() })
            .collect(),
    )
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("the package load result")
    };
    assert!(result.ok, "{:#?}", result.diagnostics);
    let mut message = launch(2.0, 400.0, 300.0);
    let MessageBody::Launch(value) = &mut message.body else { panic!("launch") };
    value.deep_link = url.map(str::to_string);
    engine.send(message);
    let out = tick(&mut engine, 3.0);
    (engine, out)
}

#[test]
fn launch_routes_decode_typed_parameters_and_first_query_values() {
    let (mut engine, launched) = routed(
        &[
            ("pages/home.dsn", HOME),
            ("pages/detail.dsn", &DETAIL.replace("$id: text", "$id: Identifier")),
            ("types.dsn", "type Identifier = text?\n"),
        ],
        Some("https://example.test/items/%C3%A7%2Fa/?count=0012.5&enabled=true&mode=two&count=bad&unknown=x"),
    );
    assert_eq!(
        navigation(&launched),
        [(
            desen_frame::NavigationOperation::Replace,
            Some("/items/%C3%A7%2Fa?count=12.5&enabled=true&mode=two"),
            None
        )]
    );
    let expected = Value::record(
        [
            (Rc::from("id"), Value::text("ç/a")),
            (Rc::from("count"), Value::Number(12.5)),
            (Rc::from("enabled"), Value::Boolean(true)),
            (Rc::from("mode"), Value::symbol("two")),
        ]
        .into_iter()
        .collect(),
    );
    assert_eq!(engine.state("screens/detail.dsn#detail", "given"), Some(expected));
}

fn input(engine: &mut Engine, t: f64, id: u64, kind: InputKind) -> TickOutput {
    engine.send(Message { t, body: MessageBody::Input(Input { id, kind }) });
    tick(engine, t + 0.1)
}

#[test]
fn visibility_lifecycle_uses_real_clipping_and_precedes_destroy() {
    let home = r#"page home

thing home
  appearance.clipping: true
  existence.opacity: 0
  geometry.size: 100
  interaction.keyboard.key("h"): set $shown = not $shown
  interaction.keyboard.key("m"): set $mounted = false
  lifecycle.appear: [add "root appear" to $log, set $width = self.geometry.space.bounds(viewport).width]
  state.local: { $shown = true, $mounted = true, $width = 0, $log: list<text> = [] }
  structure.screen: true

  thing child
    existence.mounted: $mounted
    existence.visible: $shown
    geometry.position: absolute
    geometry.position.x: 50
    geometry.size: 20
    lifecycle.appear: add "child appear" to $log
    lifecycle.disappear: add "child disappear" to $log
    lifecycle.destroy: add "child destroy" to $log

  thing clipped
    geometry.position: absolute
    geometry.position.x: 150
    geometry.size: 20
    lifecycle.appear: add "clipped appear" to $log

  thing fixed
    geometry.position: fixed
    geometry.position.x: 150
    geometry.size: 20
    lifecycle.appear: add "fixed appear" to $log

  thing zero
    geometry.size: 0
    lifecycle.appear: add "zero appear" to $log

  thing hidden
    existence.visible: false
    geometry.size: 20

    thing fixed
      geometry.position: fixed
      geometry.size: 20
      lifecycle.appear: add "hidden appear" to $log
"#;
    let (mut engine, _) = routed(&[("pages/home.dsn", home)], None);
    let root = "screens/home.dsn#home";
    let expected = |items: &[&str]| Some(Value::list(items.iter().map(|item| Value::text(item)).collect()));
    assert_eq!(engine.state(root, "log"), expected(&["root appear", "child appear", "fixed appear"]));
    assert_eq!(engine.state(root, "width"), Some(Value::Number(100.0)), "appear reads actual geometry");
    tick(&mut engine, 4.0);
    assert_eq!(engine.state(root, "log"), expected(&["root appear", "child appear", "fixed appear"]));
    engine.send(key(10.0, 1, "h", false));
    tick(&mut engine, 11.0);
    engine.send(key(20.0, 2, "h", false));
    tick(&mut engine, 21.0);
    engine.send(key(30.0, 3, "m", false));
    tick(&mut engine, 31.0);
    assert_eq!(
        engine.state(root, "log"),
        expected(&[
            "root appear",
            "child appear",
            "fixed appear",
            "child disappear",
            "child appear",
            "child disappear",
            "child destroy"
        ])
    );
}

#[test]
fn visibility_lifecycle_covers_and_reappears_only_the_actual_destination() {
    let home = HOME.replace("  state.local: { $hits = 0 }", "  state.local: { $hits = 0, $appears = 0, $disappears = 0 }\n  lifecycle.appear: increment $appears\n  lifecycle.disappear: increment $disappears\n  interaction.keyboard.key(\"n\"): navigate detail { id: \"next\" }");
    let detail = DETAIL.replace("  structure.screen: true", "  lifecycle.appear: [increment $appears, set $ready = count(self.navigation.history) == 2]\n  state.local: { $appears = 0, $ready = false }\n  structure.screen: true");
    let files = [("pages/home.dsn", home.as_str()), ("pages/detail.dsn", detail.as_str())];
    let (mut engine, _) = routed(&files, None);
    let root = "screens/home.dsn#home";
    let original = engine.find(root).unwrap();
    assert_eq!(engine.state(root, "appears"), Some(Value::Number(1.0)));
    engine.send(key(10.0, 1, "n", false));
    tick(&mut engine, 11.0);
    assert_eq!(engine.state("screens/detail.dsn#detail", "appears"), Some(Value::Number(1.0)));
    assert_eq!(engine.state("screens/detail.dsn#detail", "ready"), Some(Value::Boolean(true)));
    input(&mut engine, 20.0, 2, InputKind::Back);
    assert_eq!(engine.find(root), Some(original));
    assert_eq!(engine.state(root, "appears"), Some(Value::Number(2.0)));
    assert_eq!(engine.state(root, "disappears"), Some(Value::Number(1.0)));
    let (mut deep, _) = routed(&files, Some("/items/direct"));
    assert_eq!(deep.state("screens/detail.dsn#detail", "appears"), Some(Value::Number(1.0)));
    input(&mut deep, 20.0, 2, InputKind::Back);
    assert_eq!(deep.state(root, "appears"), Some(Value::Number(1.0)), "covered entry never appeared");
}

fn navigation(out: &TickOutput) -> Vec<(desen_frame::NavigationOperation, Option<&str>, Option<u64>)> {
    out.requests
        .iter()
        .filter_map(|r| match r {
            Request::Navigation { operation, url, input } => Some((*operation, url.as_deref(), *input)),
            _ => None,
        })
        .collect()
}

#[test]
fn destinations_preserve_covered_state_watchers_and_mount_identity() {
    let home = HOME.replace("  state.local: { $hits = 0 }", "  state.local: { $hits = 0, $width = 0 }\n  logic.when(now(100ms), changes): [increment $hits, set $width = self.geometry.space.bounds(viewport).width]\n  interaction.keyboard.key(\"n\"): navigate detail { id: \"ç/a\", count: 2, enabled: true, mode: two }");
    let (mut engine, _) = routed(&[("pages/home.dsn", &home), ("pages/detail.dsn", DETAIL)], None);
    let home_id = engine.find("screens/home.dsn#home").unwrap();
    engine.send(key(20.0, 1, "n", false));
    let pushed = tick(&mut engine, 21.0);
    assert_eq!(
        navigation(&pushed),
        [(
            desen_frame::NavigationOperation::Push,
            Some("/items/%C3%A7%2Fa?count=2&enabled=true&mode=two"),
            Some(1)
        )]
    );
    assert!(
        engine.find("screens/home.dsn#home").is_none(),
        "covered mounts are absent from layout, hit testing and semantics"
    );
    let stack = engine.state("screens/detail.dsn#detail", "stack").unwrap();
    assert!(matches!(stack, Value::List(items) if items.len() == 2));
    let quiet = tick(&mut engine, 100.0);
    assert!(quiet.diagnostics.is_empty(), "{:?}", quiet.diagnostics);
    let popped = input(&mut engine, 110.0, 2, InputKind::Back);
    assert_eq!(navigation(&popped), [(desen_frame::NavigationOperation::Back, Some("/"), Some(2))]);
    assert_eq!(
        popped.inputs,
        [InputResult { id: 2, consumed: true, text_input: false, native_drag_ready: false }]
    );
    assert_eq!(engine.find("screens/home.dsn#home"), Some(home_id));
    assert_eq!(
        engine.state("screens/home.dsn#home", "width"),
        Some(Value::Number(200.0)),
        "covered watchers retain the last settled layout"
    );
    assert_eq!(
        engine.state("screens/home.dsn#home", "hits"),
        Some(Value::Number(1.0)),
        "covered watcher kept its clock dependency and state"
    );
    let bottom = input(&mut engine, 120.0, 3, InputKind::Back);
    assert_eq!(
        bottom.inputs,
        [InputResult { id: 3, consumed: false, text_input: false, native_drag_ready: false }]
    );
    assert!(navigation(&bottom).is_empty());
}

#[test]
fn covered_destinations_reconcile_mounts_and_keyed_sources() {
    let home = r#"page home

thing home
  geometry.size: 200
  interaction.keyboard.key("n"): navigate detail { id: "next" }
  navigation.route: "/"
  navigation.transition: instant
  state.local: { $created = 0, $destroyed = 0 }
  state.derived: { $many = count(self.navigation.history) > 1, $items = $many ? [1, 2] : [1] }
  structure.screen: true

  thing back
    existence.mounted: $many
    lifecycle.mount: increment $created
    lifecycle.destroy: increment $destroyed

  thing row
    lifecycle.mount: increment $created
    lifecycle.destroy: increment $destroyed
    state.local: { $stamp: text = uid() }
    structure.each: $items as $item
"#;
    let (mut engine, _) = routed(&[("pages/home.dsn", home), ("pages/detail.dsn", DETAIL)], None);
    let root = "screens/home.dsn#home";
    let row = "screens/home.dsn#home/row[1]";
    let original_root = engine.find(root);
    let original_row = engine.find(row);
    let stamp = engine.state(row, "stamp");
    assert!(original_row.is_some());
    assert!(stamp.is_some());
    assert_eq!(engine.state(root, "created"), Some(Value::Number(1.0)));
    engine.send(key(20.0, 1, "n", false));
    let pushed = tick(&mut engine, 21.0);
    assert!(pushed.diagnostics.is_empty(), "{:#?}", pushed.diagnostics);
    assert!(engine.find(root).is_none(), "the covered destination has no visible layout");
    let popped = input(&mut engine, 30.0, 2, InputKind::Back);
    assert!(popped.diagnostics.is_empty(), "{:#?}", popped.diagnostics);
    assert_eq!(engine.find(root), original_root);
    assert_eq!(engine.find(row), original_row);
    assert_eq!(engine.state(row, "stamp"), stamp, "the kept keyed copy preserves its state");
    assert_eq!(engine.state(root, "created"), Some(Value::Number(3.0)), "both covered changes mounted");
    assert_eq!(engine.state(root, "destroyed"), Some(Value::Number(2.0)), "Back reconciled both removals");
}

#[test]
fn back_prevention_forward_mounts_and_replace_follow_real_destinations() {
    let detail = DETAIL.replace("  structure.screen: true", "  navigation.back: prevent\n  interaction.keyboard.key(\"r\"): navigate home replace\n  structure.screen: true");
    let (mut engine, _) =
        routed(&[("pages/home.dsn", HOME), ("pages/detail.dsn", &detail)], Some("/items/first"));
    let old = engine.find("screens/detail.dsn#detail").unwrap();
    let stopped = input(&mut engine, 10.0, 10, InputKind::Back);
    assert_eq!(
        stopped.inputs,
        [InputResult { id: 10, consumed: true, text_input: false, native_drag_ready: false }]
    );
    assert!(navigation(&stopped).is_empty());
    let forward = input(&mut engine, 20.0, 11, InputKind::DeepLink { url: "/items/second".into() });
    assert_eq!(
        navigation(&forward),
        [(desen_frame::NavigationOperation::Push, Some("/items/second"), Some(11))]
    );
    assert_ne!(
        engine.find("screens/detail.dsn#detail"),
        Some(old),
        "a repeated destination is a fresh mount"
    );
    engine.send(key(30.0, 12, "r", false));
    let replaced = tick(&mut engine, 31.0);
    assert_eq!(navigation(&replaced), [(desen_frame::NavigationOperation::Replace, Some("/"), Some(12))]);
    let unmatched = input(&mut engine, 40.0, 13, InputKind::DeepLink { url: "/missing".into() });
    assert_eq!(
        unmatched.inputs,
        [InputResult { id: 13, consumed: false, text_input: false, native_drag_ready: false }]
    );
    assert!(unmatched.diagnostics.iter().any(|d| d.code == "R7101"));
}

#[test]
fn route_specificity_invalid_first_values_and_same_entry_launch_are_exact() {
    let exact = DETAIL
        .replace("page detail", "page exact")
        .replace("thing detail", "thing exact")
        .replace("\"/items/:id\"", "\"/items/specific\"")
        .replace("$id: text,", "$id: text = \"literal\",");
    let files = [("pages/home.dsn", HOME), ("pages/detail.dsn", DETAIL), ("pages/exact.dsn", &exact)];
    let (mut engine, _) = routed(&files, Some("/items/specific"));
    assert!(engine.find("screens/exact.dsn#exact").is_some());
    let invalid =
        input(&mut engine, 20.0, 1, InputKind::DeepLink { url: "/items/other?count=bad&count=3".into() });
    assert!(invalid.diagnostics.iter().any(|d| d.code == "R7101"));
    let (_, launched) = routed(&files, Some("https://example.test/"));
    assert_eq!(navigation(&launched), [(desen_frame::NavigationOperation::Replace, Some("/"), None)]);
}

#[test]
fn external_url_actions_require_a_gesture_and_an_allowed_scheme() {
    let home = HOME.replace("  state.local: { $hits = 0 }", "  state.local: { $hits = 0 }\n  lifecycle.create: open url \"https://example.test/automatic\"\n  interaction.keyboard.key(\"n\"): open url \"https://example.test/docs/\"\n  interaction.keyboard.key(\"x\"): open url \"javascript:bad\"");
    let (_, denied) = routed_report(&[("pages/home.dsn", &home)], None);
    assert!(denied.diagnostics.iter().any(|d| d.code == "R7102"));
    assert!(!denied.requests.iter().any(|r| matches!(r, Request::OpenUrl { .. })));
    let launch_only = home.replace("  lifecycle.create: open url \"https://example.test/automatic\"\n", "");
    let (mut engine, _) = routed(&[("pages/home.dsn", &launch_only)], None);
    engine.send(key(10.0, 1, "n", false));
    let allowed = tick(&mut engine, 11.0);
    assert!(
        allowed
            .requests
            .iter()
            .any(|r| matches!(r, Request::OpenUrl { url } if url == "https://example.test/docs/"))
    );
    engine.send(key(20.0, 2, "x", false));
    let refused = tick(&mut engine, 21.0);
    assert!(!refused.requests.iter().any(|r| matches!(r, Request::OpenUrl { .. })));
    assert!(refused.diagnostics.iter().any(|d| d.code == "R7102"));
}

#[test]
fn destination_limit_evicts_only_the_bottom_and_preserves_the_next_mount() {
    let (mut engine, _) =
        routed(&[("pages/home.dsn", HOME), ("pages/detail.dsn", DETAIL)], Some("/items/first"));
    let first = engine.find("screens/detail.dsn#detail").unwrap();
    let mut warnings = 0;
    for i in 0..63 {
        let out = input(
            &mut engine,
            10.0 + f64::from(i),
            100 + i as u64,
            InputKind::DeepLink { url: format!("/items/{i}") },
        );
        warnings += out.diagnostics.iter().filter(|d| d.code == "R7210").count();
    }
    assert_eq!(warnings, 1);
    assert!(
        matches!(engine.state("screens/detail.dsn#detail", "stack"), Some(Value::List(items)) if items.len() == 64)
    );
    for i in 0..63 {
        input(&mut engine, 100.0 + f64::from(i), 200 + i as u64, InputKind::Back);
    }
    assert_eq!(engine.find("screens/detail.dsn#detail"), Some(first));
    let bottom = input(&mut engine, 170.0, 300, InputKind::Back);
    assert_eq!(
        bottom.inputs,
        [InputResult { id: 300, consumed: false, text_input: false, native_drag_ready: false }]
    );
}

#[test]
fn pop_restores_focus_and_the_inputs_editing_history() {
    let home = HOME.replace("  state.local: { $hits = 0 }", "  state.local: { $hits = 0, $value = \"first\" }\n  interaction.keyboard.key(\"n\"): navigate detail { id: \"next\" }").replace("  thing label\n    content.text.value: \"Home\"", "  thing field\n    geometry.size.width: 120\n    geometry.size.height: 40\n    accessibility.label: \"Field\"\n    input.type: line\n    input.value: $value\n    interaction.focus.autofocus: true");
    let (mut engine, _) = routed(&[("pages/home.dsn", &home), ("pages/detail.dsn", DETAIL)], None);
    let field = engine.find("screens/home.dsn#home/field").unwrap();
    assert_eq!(engine.input.focus.focused_thing(), Some(field));
    input(&mut engine, 5.0, 50, InputKind::Text(TextEvent::Insert { text: "!".into() }));
    assert_eq!(engine.state("screens/home.dsn#home", "value"), Some(Value::text("first!")));
    engine.send(key(10.0, 1, "n", false));
    tick(&mut engine, 11.0);
    assert_eq!(engine.input.focus.focused_thing(), None);
    input(&mut engine, 20.0, 2, InputKind::Back);
    assert_eq!(engine.input.focus.focused_thing(), Some(field));
    assert_eq!(engine.state("screens/home.dsn#home", "value"), Some(Value::text("first!")));
    let mut undo = key(30.0, 3, "z", false);
    if let MessageBody::Input(Input { kind: InputKind::Key(k), .. }) = &mut undo.body {
        k.modifiers.ctrl = true;
    }
    engine.send(undo);
    tick(&mut engine, 31.0);
    assert_eq!(
        engine.state("screens/home.dsn#home", "value"),
        Some(Value::text("first")),
        "the covered input retained its real editing undo stack"
    );
}

#[test]
fn route_checker_rejects_bad_parameters_duplicate_patterns_and_accepts_native_transitions() {
    let cases = [
        (DETAIL.replace("\"/items/:id\"", "\"/items/:missing\""), "D3402"),
        (DETAIL.replace("$id: text", "$id: list<text>"), "D3402"),
        (DETAIL.replace("\"/items/:id\"", "\"/\""), "D3403"),
    ];
    for (detail, code) in cases {
        let files = [
            ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
            ("pages/home.dsn".to_string(), HOME.as_bytes().to_vec()),
            ("pages/detail.dsn".to_string(), detail.into_bytes()),
        ];
        let (_, diagnostics) = crate::check::check_files(&files);
        assert!(diagnostics.iter().any(|d| d.code == code), "{code}: {diagnostics:#?}");
    }
    let files = [
        ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
        ("pages/home.dsn".to_string(), HOME.replace("  navigation.transition: instant\n", "").into_bytes()),
    ];
    let (package, _) = crate::check::check_files(&files);
    let unsupported = crate::compile::Program::unimplemented(&package.unwrap());
    assert!(unsupported.is_empty(), "native default push is implemented: {unsupported:#?}");
}

#[test]
fn reusable_back_actions_use_the_outgoing_screens_transition() {
    let detail = format!("{DETAIL}\n  thing back\n    structure.instance: backbutton\n");
    let template = "thing backbutton\n  structure.template: true\n  geometry.size: 40\n  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n  interaction.keyboard.key(\"b\"): navigate back\n";
    let (mut engine, _) = routed(
        &[("pages/home.dsn", HOME), ("pages/detail.dsn", &detail), ("templates/backbutton.dsn", template)],
        Some("/items/first"),
    );
    engine.send(key(10.0, 1, "b", false));
    let popped = tick(&mut engine, 11.0);
    assert_eq!(navigation(&popped), [(desen_frame::NavigationOperation::Back, Some("/"), Some(1))]);
    assert!(engine.find("screens/home.dsn#home").is_some());
}

#[test]
fn queued_back_dispatches_to_the_current_destination_before_layout() {
    let detail =
        DETAIL.replace("  structure.screen: true", "  navigation.back: prevent\n  structure.screen: true");
    let (mut engine, _) = routed(&[("pages/home.dsn", HOME), ("pages/detail.dsn", &detail)], None);
    engine.send(Message {
        t: 10.0,
        body: MessageBody::Input(Input { id: 1, kind: InputKind::DeepLink { url: "/items/first".into() } }),
    });
    engine.send(Message { t: 11.0, body: MessageBody::Input(Input { id: 2, kind: InputKind::Back }) });
    let out = tick(&mut engine, 12.0);
    assert_eq!(
        out.inputs,
        [
            InputResult { id: 1, consumed: true, text_input: false, native_drag_ready: false },
            InputResult { id: 2, consumed: true, text_input: false, native_drag_ready: false }
        ]
    );
    assert_eq!(navigation(&out), [(desen_frame::NavigationOperation::Push, Some("/items/first"), Some(1))]);
    assert!(
        engine.find("screens/detail.dsn#detail").is_some(),
        "the new destination prevented Back before its first layout"
    );
}

#[test]
fn queued_physical_inputs_use_the_current_destination_and_its_real_geometry() {
    let home = HOME.replace("  state.local: { $hits = 0 }", "  state.local: { $hits = 0 }\n  interaction.keyboard.key(\"n\"): navigate detail { id: \"first\" }\n  interaction.pointer.press: increment $hits");
    let detail = DETAIL.replace(
        "  structure.screen: true",
        "  interaction.keyboard.key(\"r\"): navigate home replace\n  structure.screen: true",
    );
    let files = [("pages/home.dsn", home.as_str()), ("pages/detail.dsn", detail.as_str())];
    let (mut engine, _) = routed(&files, None);
    engine.send(key(10.0, 1, "n", false));
    engine.send(key(11.0, 2, "r", false));
    let out = tick(&mut engine, 12.0);
    assert_eq!(
        navigation(&out),
        [
            (desen_frame::NavigationOperation::Push, Some("/items/first"), Some(1)),
            (desen_frame::NavigationOperation::Replace, Some("/"), Some(2))
        ]
    );
    assert!(
        engine.find("screens/home.dsn#home").is_some(),
        "the second key reached the newly mounted destination"
    );

    let (mut engine, _) = routed(&files, None);
    let home_id = engine.find("screens/home.dsn#home").unwrap();
    engine.send(key(10.0, 1, "n", false));
    engine.send(pointer(11.0, 2, PointerPhase::Down, 50.0, 50.0));
    let out = tick(&mut engine, 12.0);
    assert_eq!(
        out.inputs,
        [
            InputResult { id: 1, consumed: true, text_input: false, native_drag_ready: false },
            InputResult { id: 2, consumed: false, text_input: false, native_drag_ready: false }
        ]
    );
    input(&mut engine, 20.0, 3, InputKind::Back);
    assert_eq!(engine.find("screens/home.dsn#home"), Some(home_id));
    assert_eq!(
        engine.state("screens/home.dsn#home", "hits"),
        Some(Value::Number(0.0)),
        "the covered page received no pointer input through stale geometry"
    );
}

#[test]
fn browser_back_targets_restore_existing_mounts_or_reconstruct_after_reload() {
    let (mut engine, _) =
        routed(&[("pages/home.dsn", HOME), ("pages/detail.dsn", DETAIL)], Some("/items/first"));
    let first = engine.find("screens/detail.dsn#detail").unwrap();
    input(&mut engine, 10.0, 1, InputKind::DeepLink { url: "/items/second".into() });
    input(&mut engine, 20.0, 2, InputKind::DeepLink { url: "/items/third".into() });
    let back = input(
        &mut engine,
        30.0,
        3,
        InputKind::HistoryBack { url: "https://example.test/items/first?count=0".into() },
    );
    assert_eq!(engine.find("screens/detail.dsn#detail"), Some(first));
    assert_eq!(navigation(&back), [(desen_frame::NavigationOperation::Back, Some("/items/first"), Some(3))]);
    let (mut reload, _) =
        routed(&[("pages/home.dsn", HOME), ("pages/detail.dsn", DETAIL)], Some("/items/third"));
    let old = reload.find("screens/detail.dsn#detail").unwrap();
    let restored = input(&mut reload, 10.0, 4, InputKind::HistoryBack { url: "/items/first".into() });
    assert_ne!(reload.find("screens/detail.dsn#detail"), Some(old));
    assert_eq!(
        navigation(&restored),
        [(desen_frame::NavigationOperation::Back, Some("/items/first"), Some(4))]
    );
    assert!(
        matches!(reload.state("screens/detail.dsn#detail", "stack"), Some(Value::List(items)) if items.len() == 2)
    );
    let detail =
        DETAIL.replace("  structure.screen: true", "  navigation.back: prevent\n  structure.screen: true");
    let (mut prevented, _) =
        routed(&[("pages/home.dsn", HOME), ("pages/detail.dsn", &detail)], Some("/items/third"));
    let denied = input(&mut prevented, 10.0, 5, InputKind::HistoryBack { url: "/".into() });
    assert_eq!(
        denied.inputs,
        [InputResult { id: 5, consumed: true, text_input: false, native_drag_ready: false }]
    );
    assert!(navigation(&denied).is_empty());
}

/// A screen pushed over an open destination joins the tree its id lookups
/// search: a lookup during its mount, before it is on the stack, does not
/// keep missing its own things after it is.
#[test]
fn a_pushed_screen_finds_its_own_ids() {
    let home = HOME.replace(
        "  state.local: { $hits = 0 }",
        "  state.local: { $hits = 0 }\n  interaction.keyboard.key(\"n\"): navigate found",
    );
    let found = r#"page found

thing found
  structure.screen: true
  navigation.route: "/found"
  navigation.transition: instant
  geometry.size: 200
  state.local: { $extra = false, $seen: text = "" }
  state.derived: { $target = @{"target"}.content.text.value }
  lifecycle.mount: set $seen = $target ?? "missing"
  interaction.keyboard.key("x"): set $extra = not $extra

  thing target
    identity.id: "target"
    content.text.value: "hit"

  thing extra
    existence.mounted: $extra
    geometry.size: 10
"#;
    let (mut engine, _) = routed(&[("pages/home.dsn", &home), ("pages/found.dsn", found)], None);
    engine.send(key(20.0, 1, "n", false));
    let out = tick(&mut engine, 21.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    let root = "screens/found.dsn#found";
    assert!(engine.find(root).is_some(), "the pushed screen is shown");
    assert_eq!(engine.state(root, "target"), Some(Value::text("hit")), "on the stack");
    engine.send(key(30.0, 2, "x", false));
    let out = tick(&mut engine, 31.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    assert_eq!(engine.state(root, "target"), Some(Value::text("hit")), "after a mount without an id");
}
