use super::*;
use crate::diag::Severity;

fn launch(files: &[(&str, &str)]) -> Harness {
    let document = package("s", files);
    let errors: Vec<_> = crate::check::check_package(&document)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "fixture errors: {errors:#?}");
    let runtime = Runtime::new(&document);
    assert!(runtime.is_ok(), "history is a supported language capability: {:?}", runtime.as_ref().err());
    Harness::launch(&document)
}

fn change(h: &mut Harness, thing: ThingRef, input: Option<HistoryInput>, value: &str) {
    change_kind(h, thing, TaskKind::Input { activation: true }, input, value);
}

fn change_kind(h: &mut Harness, thing: ThingRef, kind: TaskKind, input: Option<HistoryInput>, value: &str) {
    h.time += 16.0;
    let host = &mut *h.host;
    h.rt.begin_task(host, kind, h.time);
    if let Some(input) = input {
        h.rt.history_input(input);
    }
    let value = if value.trim_start().starts_with('[') { value.to_owned() } else { format!("[{value}]") };
    let value = crate::syntax::parse_expr(&value).unwrap();
    let mut cx = Runtime::cx(&mut h.rt.w, host);
    dispatch::run_value(&mut cx, &mut h.rt.g, Site::Thing(thing, LayerKind::Own), &value, None);
    h.rt.end_task(host);
}

fn replay(h: &mut Harness, thing: ThingRef, redo: bool) -> bool {
    h.time += 16.0;
    h.rt.begin_task(&mut *h.host, TaskKind::Input { activation: true }, h.time);
    h.rt.history_input(HistoryInput::Keyboard);
    let changed = h.rt.history_undo(&mut *h.host, thing, redo);
    h.rt.end_task(&mut *h.host);
    changed
}

#[test]
fn map_order_changes_flow_through_state_memos_copies_watchers_storage_and_history() {
    let mut h = launch(&[
        (
            "screens/s.dsn",
            r#"thing s
  state.local: {
    $data: { values: map<number> } = { values: { a: 1, b: 2 } },
    $baseline: { values: map<number> } = $data,
    $observed: list<text> = [],
    $changes = 0,
  }
  state.derived: {
    $alias = $data,
    $keys = keys($alias.values),
    $equal = $data == $baseline,
  }
  state.history: { $data }
  state.persistence: { $data key "ordered.data" }
  logic.when($alias, changes): [increment $changes, set $observed = keys(event.value.values)]
  interaction.pointer.click: set $data = { values: { b: 2, a: 1 } }

  thing item
    structure.each: [$alias.values] as $item key "one"
    content.text.value: join(keys($item), ",")

  thing unit
    values: $alias.values
    structure.instance: unit
"#,
        ),
        (
            "templates/unit.dsn",
            r#"thing unit
  structure.template: true
  structure.parameters: { $values: map<number> }
  state.derived: { $alias = { values: $values } }
  content.text.value: join(keys($alias.values), ",")
"#,
        ),
    ]);
    let s = h.find("screens/s.dsn#s");
    let item = h.find("screens/s.dsn#s/item[\"one\"]");
    let unit = h.find("screens/s.dsn#s/unit");
    let before = h.state(s, "data");
    assert_eq!(h.state(s, "keys"), texts(&["a", "b"]));
    assert_eq!(h.leaf(item, "content.text.value"), Value::text("a,b"));
    assert_eq!(h.leaf(unit, "content.text.value"), Value::text("a,b"));

    let (_, task) = h.click(s);
    let after = h.state(s, "data");
    assert_eq!(before, after, "language equality remains independent of map order");
    assert!(!before.same(&after), "the state keeps its new observable representation");
    assert_eq!(h.state(s, "equal"), Value::Boolean(true));
    assert_eq!(h.state(s, "keys"), texts(&["b", "a"]));
    assert_eq!(h.state(s, "observed"), texts(&["b", "a"]));
    assert_eq!(h.state(s, "changes"), Value::Number(1.0));
    assert_eq!(h.leaf(item, "content.text.value"), Value::text("b,a"));
    assert_eq!(h.leaf(unit, "content.text.value"), Value::text("b,a"));
    let address = persist::address("test", "app", "ordered.data", &[]);
    let blob = h.rt.store().get(&address).unwrap();
    assert!(persist::decode(blob).unwrap().same(&after));
    assert_eq!(task.effects, vec![Effect::StorageWrite { address, blob: blob.clone() }]);

    assert!(replay(&mut h, s, false));
    assert!(h.state(s, "data").same(&before));
    assert_eq!(h.state(s, "keys"), texts(&["a", "b"]));
    assert_eq!(h.state(s, "observed"), texts(&["a", "b"]));
    assert_eq!(h.leaf(item, "content.text.value"), Value::text("a,b"));
    assert_eq!(h.leaf(unit, "content.text.value"), Value::text("a,b"));
    assert_eq!(h.state(s, "changes"), Value::Number(2.0));
    assert!(replay(&mut h, s, true));
    assert!(h.state(s, "data").same(&after));
    assert_eq!(h.state(s, "keys"), texts(&["b", "a"]));
    assert_eq!(h.leaf(item, "content.text.value"), Value::text("b,a"));
    assert_eq!(h.leaf(unit, "content.text.value"), Value::text("b,a"));
    assert_eq!(h.state(s, "changes"), Value::Number(3.0));

    // The same representation is still a no-op and does not erase redo.
    assert!(replay(&mut h, s, false));
    change(&mut h, s, None, "set $data = { values: { a: 1, b: 2 } }");
    assert_eq!(h.state(s, "changes"), Value::Number(4.0));
    assert!(replay(&mut h, s, true));
    assert!(h.state(s, "data").same(&after));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn authored_map_order_command_apply_and_undo_keep_the_exact_document() {
    let mut h = launch(&[(
        "screens/s.dsn",
        r#"thing s
  state.local: {
    $document: desen::Package = parse-package({
      "package.dsn": "desen 1\n\npackage test/authored\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
      "pages/home.dsn": "page home\n\nthing home\n  settings: \{ a: 1, b: 2 \}\n  structure.instance: unit\n",
      "templates/unit.dsn": "thing unit\n  structure.template: true\n  structure.parameters: \{ $settings: map<number> \}\n",
    }).document,
    $published: desen::Package = $document,
    $refusal: text?,
  }
  state.history: { $document }
  state.derived: { $files = format-package($document).files }
  logic.when($document, changes): set $published = event.value
  interaction.pointer.click: [
    let $done = run-commands($document, [{ op: set, target: "pages/home.dsn#home@settings", value: { b: 2, a: 1 } }]),
    set $refusal = $done.refusal,
    if $done.refusal == none then set $document = $done.document,
  ]
"#,
    )]);
    let s = h.find("screens/s.dsn#s");
    let before = h.state(s, "document");
    let before_files = h.state(s, "files");
    h.click(s);
    assert_eq!(h.state(s, "refusal"), Value::None);
    let after = h.state(s, "document");
    let after_files = h.state(s, "files");
    assert_eq!(before, after);
    assert!(!before.same(&after), "the accepted authored order must reach the state cell");
    assert_ne!(before_files, after_files, "canonical source observes the reordered map");
    assert!(h.state(s, "published").same(&after), "a document watcher forwards the exact edit");
    assert!(replay(&mut h, s, false));
    assert!(h.state(s, "document").same(&before));
    assert_eq!(h.state(s, "files"), before_files);
    assert!(h.state(s, "published").same(&before));
    assert!(replay(&mut h, s, true));
    assert!(h.state(s, "document").same(&after));
    assert_eq!(h.state(s, "files"), after_files);
    assert!(h.state(s, "published").same(&after));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn mount_and_initial_layout_seed_empty_history_before_later_layout_writes() {
    let mut h = launch(&[(
        "screens/s.dsn",
        r#"thing s
  state.local: { $n = 0, $double = 0, $x = 50 }
  state.history: { $n, $double, $x }
  state.derived: { $canUndo = @s.state.history.can-undo, $canRedo = @s.state.history.can-redo }
  lifecycle.create: set $n = 1
  lifecycle.mount: set $n = 4
  logic.when($n > 0): set $double = 2 * $n
  logic.when($n, changes): set $double = 2 * event.value
  logic.when($x, changes): set $n = event.value

  thing positioned
    geometry.position.x: $x

  thing idle
    state.local: { $y = 0 }
    state.history: { $y }

    thing positioned
      geometry.position.x: $y
"#,
    )]);
    let s = h.find("screens/s.dsn#s");
    let positioned = h.find("screens/s.dsn#s/positioned");
    let idle = h.find("screens/s.dsn#s/idle");
    let idle_positioned = h.find("screens/s.dsn#s/idle/positioned");
    let leaf = Leaf::of("geometry.position.x").unwrap();
    assert_eq!(h.state(s, "n"), Value::Number(4.0));
    assert_eq!(h.state(s, "double"), Value::Number(8.0));
    assert_eq!(h.state(s, "canUndo"), Value::Boolean(false));
    assert_eq!(h.state(s, "canRedo"), Value::Boolean(false));
    assert!(!replay(&mut h, s, false), "mount handlers and their first watcher are the baseline");

    h.time += 16.0;
    h.rt.begin_task(&mut *h.host, TaskKind::Layout, h.time);
    h.rt.history_sync(true);
    h.rt.builtin_write(&mut *h.host, positioned, leaf, Value::Number(40.0)).unwrap();
    h.rt.history_sync(false);
    h.rt.end_task(&mut *h.host);
    assert_eq!(h.state(s, "n"), Value::Number(40.0));
    assert_eq!(h.state(s, "double"), Value::Number(80.0));
    assert_eq!(
        h.state(s, "canUndo"),
        Value::Boolean(false),
        "initial normalization settles into the baseline"
    );
    h.rt.history_layout_complete();
    assert!(!replay(&mut h, s, false));

    h.time += 16.0;
    h.rt.begin_task(&mut *h.host, TaskKind::Layout, h.time);
    h.rt.history_sync(true);
    h.rt.builtin_write(&mut *h.host, positioned, leaf, Value::Number(30.0)).unwrap();
    h.rt.builtin_write(&mut *h.host, idle_positioned, leaf, Value::Number(5.0)).unwrap();
    h.rt.history_sync(false);
    h.rt.end_task(&mut *h.host);
    assert_eq!(h.state(s, "n"), Value::Number(30.0));
    assert!(replay(&mut h, s, false), "a later cause-less layout write is an ordinary step");
    assert_eq!(h.state(s, "x"), Value::Number(40.0));
    assert_eq!(h.state(s, "n"), Value::Number(40.0));
    assert_eq!(h.state(s, "double"), Value::Number(80.0));
    assert!(replay(&mut h, idle, false), "initial layout completion also consumes unchanged stacks");
    assert_eq!(h.state(idle, "y"), Value::Number(0.0));
    assert!(!replay(&mut h, s, false));
    assert!(!replay(&mut h, idle, false));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn template_and_each_remount_seed_new_histories_without_erasing_ancestor_edits() {
    let mut h = launch(&[
        (
            "screens/s.dsn",
            r#"thing s
  state.local: { $items: list<number> = [1], $shown = true, $revisions = 0 }
  state.history: { $revisions }

  thing item
    structure.each: $items as $item key $item
    existence.mounted: $shown
    structure.instance: unit
    state.local: { $outer = 0 }
    state.history: { $outer }
    lifecycle.mount: [set $outer = 7, increment $revisions]
    interaction.pointer.click: increment $outer
    interaction.pointer.double-click: undo $outer
    content.text.size: self.state.history.can-undo ? 20 : 10
"#,
        ),
        (
            "templates/unit.dsn",
            r#"thing unit
  structure.template: true
  state.local: { $inner = 0 }
  state.history: { $inner }
  lifecycle.create: set $inner = 1
  lifecycle.mount: set $inner = 3
  interaction.pointer.click: increment $inner
  interaction.pointer.context: undo $inner
  content.text.value: self.state.history.can-undo ? "true" : "false"
"#,
        ),
    ]);
    let s = h.find("screens/s.dsn#s");
    let mut item = h.find("screens/s.dsn#s/item[1]");
    assert_eq!(h.state(s, "revisions"), Value::Number(1.0));
    assert!(!replay(&mut h, s, false));
    for revision in 1..=3 {
        assert_eq!(h.state(item, "inner"), Value::Number(3.0));
        assert_eq!(h.state(item, "outer"), Value::Number(7.0));
        assert_eq!(h.leaf(item, "content.text.value"), Value::text("false"));
        assert_eq!(h.leaf(item, "content.text.size"), Value::Number(10.0));
        assert!(crate::runtime::history::available_owner(&h.rt.w, item, false).is_none());
        h.click(item);
        assert_eq!(h.state(item, "inner"), Value::Number(4.0));
        assert_eq!(h.state(item, "outer"), Value::Number(8.0));
        h.fire(item, "interaction.pointer.double-click", Payload::none());
        assert_eq!(h.state(item, "outer"), Value::Number(7.0));
        assert_eq!(h.leaf(item, "content.text.value"), Value::text("true"));
        h.fire(item, "interaction.pointer.context", Payload::none());
        assert_eq!(h.state(item, "inner"), Value::Number(3.0));
        assert!(crate::runtime::history::available_owner(&h.rt.w, item, false).is_none());
        if revision < 3 {
            change(&mut h, s, None, "set $shown = false");
            change(&mut h, s, None, "set $shown = true");
            let next = h.find("screens/s.dsn#s/item[1]");
            assert_ne!(next, item);
            item = next;
            assert_eq!(h.state(s, "revisions"), Value::Number((revision + 1) as f64));
            assert!(
                replay(&mut h, s, false),
                "a newly mounted child's write to an established ancestor is undoable"
            );
            assert_eq!(h.state(s, "revisions"), Value::Number(revision as f64));
            change(&mut h, s, None, "increment $revisions");
        }
    }
    assert!(h.diagnostics().is_empty());
}

#[test]
fn local_history_records_the_whole_task_and_replays_ordinary_writes() {
    let mut h = launch(&[(
        "screens/s.dsn",
        "thing s\n  state.local: { $n = 0, $double = 0, $log: list<number> = [] }\n  state.history: { $n, $double }\n  state.persistence: { $n key \"count\" }\n  state.derived: { $canUndo = @s.state.history.can-undo, $canRedo = @s.state.history.can-redo }\n  logic.when($n, changes): [if event.value > 0 then set $double = 2 * event.value, add event.value to $log]\n  interaction.pointer.click: increment $n\n  interaction.pointer.double-click: undo $n\n  interaction.pointer.context: redo $n\n",
    )]);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.state(s, "canUndo"), Value::Boolean(false));
    let (_, task) = h.click(s);
    assert_eq!(h.state(s, "n"), Value::Number(1.0));
    assert_eq!(h.state(s, "double"), Value::Number(2.0));
    assert_eq!(h.state(s, "canUndo"), Value::Boolean(true));
    assert_eq!(h.state(s, "canRedo"), Value::Boolean(false));
    assert_eq!(task.effects.len(), 1, "persistence observes the committed edit");
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(s, "n"), Value::Number(0.0));
    assert_eq!(h.state(s, "double"), Value::Number(0.0));
    assert_eq!(h.state(s, "log"), Value::list(vec![Value::Number(1.0), Value::Number(0.0)]));
    assert_eq!(h.state(s, "canUndo"), Value::Boolean(false));
    assert_eq!(h.state(s, "canRedo"), Value::Boolean(true));
    assert_eq!(task.effects.len(), 1, "undo is also a persisted ordinary write");
    h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(h.state(s, "n"), Value::Number(1.0));
    assert_eq!(h.state(s, "double"), Value::Number(2.0));
    change(&mut h, s, None, "[undo $n, set $n = 3]");
    assert_eq!(h.state(s, "n"), Value::Number(3.0));
    assert_eq!(h.state(s, "double"), Value::Number(6.0));
    assert!(!replay(&mut h, s, true), "a new edit clears redo");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "n"), Value::Number(0.0), "the write after undo opened a new step");
    assert!(h.diagnostics().is_empty());
}

#[test]
fn clear_history_replaces_a_document_baseline_including_the_open_input_step() {
    let mut h = launch(&[(
        "screens/s.dsn",
        r#"thing s
  state.local: {
    $document: desen::Package = parse-package({
      "package.dsn": "desen 1\n\npackage test/old\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
      "pages/page-1.dsn": "page page-1\n",
    }).document,
    $next: desen::Package = parse-package({
      "package.dsn": "desen 1\n\npackage test/new\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
      "pages/page-1.dsn": "page page-1\n",
    }).document,
    $positions: map<number> = {},
    $empty = false,
  }
  state.history: { $document, $positions }
  state.derived: { $canUndo = self.state.history.can-undo, $canRedo = self.state.history.can-redo }
  interaction.pointer.context: [set $document = $next, set $positions = {}, clear-history $document, set $empty = not self.state.history.can-undo and not self.state.history.can-redo]

  thing other
    state.local: { $count = 0 }
    state.history: { $count }
    interaction.pointer.click: increment $count
"#,
    )]);
    let s = h.find("screens/s.dsn#s");
    let other = h.find("screens/s.dsn#s/other");
    h.click(other);
    change(&mut h, s, None, "[set $document.manifest.version = \"0.0.1\", set $positions = { one: 10 }]");
    change(&mut h, s, None, "set $document.manifest.version = \"0.0.2\"");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "canRedo"), Value::Boolean(true));
    change(&mut h, s, Some(HistoryInput::PointerPress(9)), "set $document.manifest.version = \"0.0.3\"");
    h.fire(s, "interaction.pointer.context", Payload::none());
    let baseline = h.state(s, "next");
    assert_eq!(h.state(s, "document"), baseline);
    assert_eq!(h.state(s, "positions"), Value::record(crate::value::Record::new()));
    assert_eq!(h.state(s, "empty"), Value::Boolean(true), "the action updates readouts immediately");
    assert_eq!(h.state(s, "canUndo"), Value::Boolean(false));
    assert_eq!(h.state(s, "canRedo"), Value::Boolean(false));
    assert!(!replay(&mut h, s, false));
    assert!(!replay(&mut h, s, true));
    change(&mut h, s, None, "[set $document.manifest.version = \"0.0.1\", set $positions = { two: 20 }]");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "document"), baseline, "new edits undo only to the new document");
    assert_eq!(h.state(s, "positions"), Value::record(crate::value::Record::new()));
    assert!(!replay(&mut h, s, false));
    assert!(replay(&mut h, other, false), "clearing one owner's stack keeps another owner's step");
    assert_eq!(h.state(other, "count"), Value::Number(0.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn clear_history_records_later_writes_and_forgets_replayed_layout_causes() {
    let mut h = launch(&[(
        "screens/s.dsn",
        "thing s\n  state.local: { $x = 0 }\n  state.history: { $x }\n  interaction.pointer.click: clear-history $x\n\n  thing positioned\n    geometry.position.x: $x\n",
    )]);
    let s = h.find("screens/s.dsn#s");
    let positioned = h.find("screens/s.dsn#s/positioned");
    change(&mut h, s, None, "[set $x = 10, clear-history $x, set $x = 20]");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "x"), Value::Number(10.0));
    assert!(!replay(&mut h, s, false));
    h.click(s);
    h.time += 16.0;
    h.rt.begin_task(&mut *h.host, TaskKind::Layout, h.time);
    h.rt.history_sync(true);
    h.rt.builtin_write(
        &mut *h.host,
        positioned,
        Leaf::of("geometry.position.x").unwrap(),
        Value::Number(8.0),
    )
    .unwrap();
    h.rt.history_sync(false);
    h.rt.end_task(&mut *h.host);
    assert!(replay(&mut h, s, false), "the cleared stack has no old replay suppression");
    assert_eq!(h.state(s, "x"), Value::Number(10.0));
    assert!(!replay(&mut h, s, false));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn failed_clear_history_values_and_transactions_restore_old_steps_and_readouts() {
    let grow = vec!["set $t = \"{$t}{$t}\""; 20].join(", ");
    let many = vec!["$t"; 95].join(", ");
    let source = format!(
        "thing s\n  state.local: {{ $n = 0, $t = \"x\", $m: list<text> = [] }}\n  state.history: {{ $n, $m }}\n  state.derived: {{ $canUndo = self.state.history.can-undo, $canRedo = self.state.history.can-redo }}\n  interaction.pointer.click: increment $n\n  interaction.pointer.double-click: [clear-history $n, let $zero = $n - $n, set $n = 1 / $zero]\n  interaction.pointer.context: [clear-history $n, {grow}, set $m = [{many}]]\n"
    );
    let mut h = launch(&[("screens/s.dsn", &source)]);
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    h.click(s);
    assert!(replay(&mut h, s, false));
    for action in ["interaction.pointer.double-click", "interaction.pointer.context"] {
        h.fire(s, action, Payload::none());
        assert_eq!(h.state(s, "n"), Value::Number(1.0));
        assert_eq!(h.state(s, "t"), Value::text("x"));
        assert_eq!(h.state(s, "m"), Value::list(Vec::new()));
        assert_eq!(h.state(s, "canUndo"), Value::Boolean(true));
        assert_eq!(h.state(s, "canRedo"), Value::Boolean(true));
        let expected = if action.ends_with("double-click") { "R7004" } else { "R7206" };
        assert!(h.diagnostics().iter().any(|d| d.starts_with(expected)));
    }
    assert!(replay(&mut h, s, true));
    assert_eq!(h.state(s, "n"), Value::Number(2.0));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "n"), Value::Number(1.0));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "n"), Value::Number(0.0));
    assert!(!replay(&mut h, s, false));
}

#[test]
fn failed_values_and_transactions_restore_history_and_availability() {
    let grow = vec!["set $t = \"{$t}{$t}\""; 20].join(", ");
    let many = vec!["$t"; 95].join(", ");
    let source = format!(
        "thing s\n  state.local: {{ $n = 0, $t = \"x\", $m: list<text> = [] }}\n  state.history: {{ $n, $m }}\n  state.derived: {{ $canUndo = @s.state.history.can-undo, $canRedo = @s.state.history.can-redo }}\n  interaction.pointer.click: increment $n\n  interaction.pointer.double-click: [undo $n, let $zero = $n - $n, set $n = 1 / $zero]\n  interaction.pointer.context: [undo $n, {grow}, set $m = [{many}]]\n"
    );
    let mut h = launch(&[("screens/s.dsn", &source)]);
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(s, "n"), Value::Number(1.0));
    assert_eq!(h.state(s, "canUndo"), Value::Boolean(true));
    assert_eq!(h.state(s, "canRedo"), Value::Boolean(false));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7004")));
    h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(h.state(s, "n"), Value::Number(1.0));
    assert_eq!(h.state(s, "t"), Value::text("x"));
    assert_eq!(h.state(s, "m"), Value::list(Vec::new()));
    assert_eq!(h.state(s, "canUndo"), Value::Boolean(true));
    assert_eq!(h.state(s, "canRedo"), Value::Boolean(false));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7206")));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "n"), Value::Number(0.0));
    assert!(!replay(&mut h, s, false), "rollback added no second step");
}

#[test]
fn pointer_keyboard_and_typing_boundaries_preserve_steps() {
    let mut h = launch(&[(
        "screens/s.dsn",
        "thing s\n  state.local: { $n = 0, $text = \"\", $length = 0 }\n  state.history: { $n, $text, $length }\n  logic.when($text, changes): set $length = count($text)\n\n  thing field\n    input.value: $text\n\n  thing empty\n    state.local: { $unused = 0 }\n    state.history: { $unused }\n",
    )]);
    let s = h.find("screens/s.dsn#s");
    let field = h.find("screens/s.dsn#s/field");
    let empty = h.find("screens/s.dsn#s/empty");
    change(&mut h, s, Some(HistoryInput::PointerPress(9)), "set $n = 1");
    change(&mut h, s, None, "set $n = 2");
    change(&mut h, s, Some(HistoryInput::Boundary), "set $n = 3");
    change(&mut h, s, Some(HistoryInput::Keyboard), "set $n = 4");
    change(&mut h, s, None, "set $n = 5");
    change_kind(&mut h, s, TaskKind::Environment, None, "set $n = 7");
    change_kind(&mut h, s, TaskKind::Layout, None, "set $n = 8");
    change(&mut h, s, Some(HistoryInput::PointerEnd(9)), "set $n = 6");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "n"), Value::Number(4.0));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "n"), Value::Number(3.0));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "n"), Value::Number(0.0));
    assert!(h.rt.history_bound(&mut *h.host, field, Leaf::of("input.value").unwrap()));
    let type_text = |h: &mut Harness, value: &str| {
        h.time += 20.0;
        h.rt.begin_task(&mut *h.host, TaskKind::Input { activation: true }, h.time);
        h.rt.history_input(HistoryInput::Keyboard);
        let action = crate::syntax::parse_expr("[increment $n]").unwrap();
        let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
        dispatch::run_value(&mut cx, &mut h.rt.g, Site::Thing(s, LayerKind::Own), &action, None);
        h.rt.history_input(HistoryInput::Typing { thing: field });
        h.rt.builtin_write(&mut *h.host, field, Leaf::of("input.value").unwrap(), Value::text(value))
            .unwrap();
        h.rt.end_task(&mut *h.host);
        // Key releases carry no edit and do not end consecutive typing.
        h.time += 1.0;
        h.rt.begin_task(&mut *h.host, TaskKind::Input { activation: false }, h.time);
        h.rt.history_input(HistoryInput::Keyboard);
        h.rt.end_task(&mut *h.host);
    };
    type_text(&mut h, "a");
    type_text(&mut h, "ab");
    assert_eq!(h.state(s, "n"), Value::Number(2.0));
    assert_eq!(h.state(s, "length"), Value::Number(2.0));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "text"), Value::text(""));
    assert_eq!(h.state(s, "n"), Value::Number(0.0), "the accepted edit includes its earlier handler");
    assert_eq!(h.state(s, "length"), Value::Number(0.0), "its watcher belongs to the same step");
    type_text(&mut h, "c");
    change(&mut h, empty, None, "undo $unused");
    type_text(&mut h, "cd");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "text"), Value::text("c"), "even an empty undo closes typing");
    type_text(&mut h, "ce");
    h.time += crate::interaction::constants::TYPING_MERGE_MS;
    type_text(&mut h, "cef");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "text"), Value::text("ce"));
    type_text(&mut h, "ceg");
    change(&mut h, s, Some(HistoryInput::Boundary), "[]");
    type_text(&mut h, "cegh");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "text"), Value::text("ceg"));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn layer_stacks_keyed_lifetimes_and_limits_are_independent() {
    let mut h = launch(&[
        (
            "screens/s.dsn",
            "thing s\n  state.local: { $items: list<number> = [1, 2], $shown = true }\n\n  thing item\n    structure.each: $items as $item key $item\n    existence.mounted: $shown\n    structure.instance: unit\n    state.local: { $outer = 0 }\n    state.history: { $outer }\n    interaction.pointer.click: increment $outer\n    interaction.pointer.double-click: undo $outer\n    content.text.size: self.state.history.can-undo ? 20 : 10\n",
        ),
        (
            "templates/unit.dsn",
            "thing unit\n  structure.template: true\n  state.local: { $inner = 0, $caption = \"\" }\n  state.history: { $inner, $caption }\n  interaction.pointer.click: increment $inner\n  interaction.pointer.context: undo $inner\n  content.text.value: self.state.history.can-undo ? \"true\" : \"false\"\n\n  thing field\n    input.value: $caption\n",
        ),
    ]);
    let s = h.find("screens/s.dsn#s");
    let a = h.find("screens/s.dsn#s/item[1]");
    let b = h.find("screens/s.dsn#s/item[2]");
    h.click(a);
    assert_eq!(h.state(a, "outer"), Value::Number(1.0));
    assert_eq!(h.leaf(a, "content.text.value"), Value::text("true"));
    h.fire(a, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(a, "outer"), Value::Number(0.0));
    assert_eq!(h.leaf(a, "content.text.value"), Value::text("true"), "template stack is still undoable");
    assert_eq!(h.leaf(a, "content.text.size"), Value::Number(10.0));
    h.fire(a, "interaction.pointer.context", Payload::none());
    assert_eq!(h.leaf(a, "content.text.value"), Value::text("false"));
    assert_eq!(h.state(b, "outer"), Value::Number(0.0));
    let field = h.find("screens/s.dsn#s/item[2]/.field");
    assert!(h.rt.history_bound(&mut *h.host, field, Leaf::of("input.value").unwrap()));
    h.time += 16.0;
    h.rt.begin_task(&mut *h.host, TaskKind::Input { activation: true }, h.time);
    h.rt.history_input(HistoryInput::Typing { thing: field });
    h.rt.builtin_write(&mut *h.host, field, Leaf::of("input.value").unwrap(), Value::text("caption"))
        .unwrap();
    h.rt.end_task(&mut *h.host);
    assert_eq!(h.leaf(b, "content.text.size"), Value::Number(10.0), "own history is empty");
    assert_eq!(h.leaf(b, "content.text.value"), Value::text("true"));
    assert_eq!(h.rt.history_nearest(field, false), Some(b));
    assert!(replay(&mut h, b, false), "the built-in selects the eligible template block");
    assert_eq!(h.leaf(field, "input.value"), Value::text(""));
    assert_eq!(h.leaf(b, "content.text.value"), Value::text("false"));
    for _ in 0..101 {
        h.click(a);
    }
    change(&mut h, s, None, "set $items = [2, 1]");
    assert_eq!(h.find("screens/s.dsn#s/item[1]"), a);
    assert_eq!(h.state(a, "inner"), Value::Number(101.0));
    for remaining in (1..=100).rev() {
        assert_eq!(h.leaf(a, "content.text.size"), Value::Number(20.0));
        h.fire(a, "interaction.pointer.double-click", Payload::none());
        assert_eq!(h.state(a, "outer"), Value::Number(remaining as f64));
    }
    assert_eq!(h.leaf(a, "content.text.size"), Value::Number(10.0));
    assert_eq!(h.leaf(a, "content.text.value"), Value::text("true"));
    h.fire(a, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(a, "outer"), Value::Number(1.0), "the oldest own step was evicted");
    assert_eq!(h.state(a, "inner"), Value::Number(101.0), "the template history was not replayed");
    assert_eq!(
        h.leaf(a, "content.text.value"),
        Value::text("true"),
        "the own action leaves the template stack intact"
    );
    change(&mut h, s, None, "set $shown = false");
    change(&mut h, s, None, "set $shown = true");
    let next = h.find("screens/s.dsn#s/item[1]");
    assert_ne!(next, a);
    assert_eq!(h.state(next, "outer"), Value::Number(0.0));
    assert_eq!(h.rt.history_nearest(next, false), None);
    assert!(h.diagnostics().is_empty());
}

#[test]
fn layout_sync_joins_its_cells_causal_step_and_replay_does_not_record() {
    let mut h = launch(&[(
        "screens/s.dsn",
        "thing s\n  state.local: { $a = 0, $b = 0 }\n  state.history: { $a, $b }\n\n  thing a\n    geometry.position.x: $a\n\n  thing b\n    geometry.position.x: $b\n",
    )]);
    let s = h.find("screens/s.dsn#s");
    let a = h.find("screens/s.dsn#s/a");
    let b = h.find("screens/s.dsn#s/b");
    let leaf = Leaf::of("geometry.position.x").unwrap();
    change(&mut h, s, None, "set $a = 10");
    change(&mut h, s, None, "set $b = 20");
    h.time += 16.0;
    h.rt.begin_task(&mut *h.host, TaskKind::Layout, h.time);
    h.rt.history_sync(true);
    h.rt.builtin_write(&mut *h.host, a, leaf, Value::Number(8.0)).unwrap();
    h.rt.builtin_write(&mut *h.host, b, leaf, Value::Number(16.0)).unwrap();
    h.rt.history_sync(false);
    h.rt.end_task(&mut *h.host);
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "a"), Value::Number(8.0));
    assert_eq!(h.state(s, "b"), Value::Number(0.0));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "a"), Value::Number(0.0));
    assert!(!replay(&mut h, s, false), "sync created no extra step");
    assert!(replay(&mut h, s, true));
    assert_eq!(h.state(s, "a"), Value::Number(8.0));
    assert!(replay(&mut h, s, true));
    assert_eq!(h.state(s, "b"), Value::Number(16.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn history_snapshots_keep_the_same_immutable_file_references() {
    let mut h = launch(&[(
        "screens/s.dsn",
        "thing s\n  state.local: { $file: file? }\n  state.history: { $file }\n  interaction.pointer.click: [let $picked = self.data.package.files[\"first.bin\"], match $picked { file: set $file = $picked, _: [] }]\n  interaction.pointer.context: [let $picked = self.data.package.files[\"second.bin\"], match $picked { file: set $file = $picked, _: [] }]\n",
    )]);
    let s = h.find("screens/s.dsn#s");
    h.rt.set_package_files(vec![("first.bin".into(), vec![1, 2, 3]), ("second.bin".into(), vec![1, 2, 3])]);
    h.click(s);
    let Value::File(first) = h.state(s, "file") else { panic!("a file") };
    h.fire(s, "interaction.pointer.context", Payload::none());
    let Value::File(second) = h.state(s, "file") else { panic!("a file") };
    assert_ne!(first, second, "equal bytes remain distinct files");
    assert!(replay(&mut h, s, false));
    let Value::File(restored) = h.state(s, "file") else { panic!("a file") };
    assert!(crate::value::FileRef::ptr_eq(&restored, &first));
    assert_eq!(restored.bytes(), Some(&[1, 2, 3][..]));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "file"), Value::None);
    assert!(replay(&mut h, s, true));
    assert_eq!(h.state(s, "file"), Value::File(first));
    assert!(replay(&mut h, s, true));
    let Value::File(restored) = h.state(s, "file") else { panic!("a file") };
    assert!(crate::value::FileRef::ptr_eq(&restored, &second));
    assert!(h.diagnostics().is_empty());
}

/// A stack whose units arrive in separate tasks: `unit` applies one unit in
/// the history group keyed `$job`, `unit` double-click joins the group
/// without a change, `unit` context starts the next job, and `user` edits
/// outside any group.
const GROUPED: &str = "thing s
  state.local: { $doc: list<number> = [], $job = 1 }
  state.history: { $doc }
  state.derived: { $canUndo = self.state.history.can-undo, $canRedo = self.state.history.can-redo }

  thing unit
    interaction.pointer.click: [group-history $doc by $job, add count($doc) + 1 to $doc]
    interaction.pointer.double-click: group-history $doc by $job
    interaction.pointer.context: set $job = $job + 1

  thing user
    interaction.pointer.click: add 0 to $doc
";

fn numbers(values: &[f64]) -> Value {
    Value::list(values.iter().map(|n| Value::Number(*n)).collect())
}

/// 04 §4.3 item 5: the steps of tasks that join one history group are one
/// step, so one undo restores the document before the first unit and one
/// redo the document after the last; undo and redo end the group.
#[test]
fn group_history_joins_units_of_several_tasks_into_one_undo_and_redo_step() {
    let mut h = launch(&[("screens/s.dsn", GROUPED)]);
    let s = h.find("screens/s.dsn#s");
    let unit = h.find("screens/s.dsn#s/unit");
    for _ in 0..3 {
        h.fire(unit, "interaction.pointer.click", Payload::none());
    }
    assert_eq!(h.state(s, "doc"), numbers(&[1.0, 2.0, 3.0]), "each unit is applied when it arrives");
    assert_eq!(h.state(s, "canUndo"), Value::Boolean(true));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "doc"), numbers(&[]), "one undo restores the document before the first unit");
    assert_eq!(h.state(s, "canUndo"), Value::Boolean(false));
    assert!(replay(&mut h, s, true));
    assert_eq!(h.state(s, "doc"), numbers(&[1.0, 2.0, 3.0]), "one redo restores the document after the last");
    assert_eq!(h.state(s, "canRedo"), Value::Boolean(false));
    h.fire(unit, "interaction.pointer.click", Payload::none());
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "doc"), numbers(&[1.0, 2.0, 3.0]), "a unit after redo opens a new step");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "doc"), numbers(&[]));
    assert!(!replay(&mut h, s, false));
    assert!(h.diagnostics().is_empty());
}

/// 04 §4.3 item 5: a change of the stack outside the group ends it; that
/// edit is its own step, and later units of the same key open a new one.
#[test]
fn a_user_edit_between_grouped_units_ends_the_history_group() {
    let mut h = launch(&[("screens/s.dsn", GROUPED)]);
    let s = h.find("screens/s.dsn#s");
    let unit = h.find("screens/s.dsn#s/unit");
    let user = h.find("screens/s.dsn#s/user");
    h.fire(unit, "interaction.pointer.click", Payload::none());
    h.fire(unit, "interaction.pointer.click", Payload::none());
    h.fire(user, "interaction.pointer.click", Payload::none());
    h.fire(unit, "interaction.pointer.click", Payload::none());
    assert_eq!(h.state(s, "doc"), numbers(&[1.0, 2.0, 0.0, 4.0]));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "doc"), numbers(&[1.0, 2.0, 0.0]), "the unit after the edit is a new step");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "doc"), numbers(&[1.0, 2.0]), "undo then undoes only the user edit");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "doc"), numbers(&[]), "the units before the edit are one step");
    assert!(!replay(&mut h, s, false));
    assert!(h.diagnostics().is_empty());
}

/// 04 §4.3 item 5: a task that joins a group without a change adds no step
/// and does not end the group.
#[test]
fn an_empty_history_group_adds_no_step() {
    let mut h = launch(&[("screens/s.dsn", GROUPED)]);
    let s = h.find("screens/s.dsn#s");
    let unit = h.find("screens/s.dsn#s/unit");
    h.fire(unit, "interaction.pointer.double-click", Payload::none());
    assert_eq!(h.state(s, "canUndo"), Value::Boolean(false));
    assert!(!replay(&mut h, s, false), "an empty group is no step");
    h.fire(unit, "interaction.pointer.click", Payload::none());
    h.fire(unit, "interaction.pointer.double-click", Payload::none());
    h.fire(unit, "interaction.pointer.click", Payload::none());
    assert_eq!(h.state(s, "doc"), numbers(&[1.0, 2.0]));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "doc"), numbers(&[]), "the empty task kept the group whole");
    assert!(!replay(&mut h, s, false));
    assert!(h.diagnostics().is_empty());
}

/// 04 §4.3 item 5: typing keeps its merged step open and that step joins
/// its history group when it closes, whether `group-history` ran before
/// the edit or after it; a later unit of the same key joins it too.
#[test]
fn a_typing_step_joins_its_history_group_when_it_closes() {
    let mut h = launch(&[(
        "screens/s.dsn",
        "thing s\n  state.local: { $text = \"\", $job = 1 }\n  state.history: { $text }\n\n  thing field\n    input.value: $text\n",
    )]);
    let s = h.find("screens/s.dsn#s");
    let field = h.find("screens/s.dsn#s/field");
    assert!(h.rt.history_bound(&mut *h.host, field, Leaf::of("input.value").unwrap()));
    let type_text = |h: &mut Harness, value: &str, before: bool| {
        h.time += 20.0;
        h.rt.begin_task(&mut *h.host, TaskKind::Input { activation: true }, h.time);
        h.rt.history_input(HistoryInput::Keyboard);
        let group = crate::syntax::parse_expr("[group-history $text by $job]").unwrap();
        if before {
            let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
            dispatch::run_value(&mut cx, &mut h.rt.g, Site::Thing(s, LayerKind::Own), &group, None);
        }
        h.rt.history_input(HistoryInput::Typing { thing: field });
        h.rt.builtin_write(&mut *h.host, field, Leaf::of("input.value").unwrap(), Value::text(value))
            .unwrap();
        if !before {
            let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
            dispatch::run_value(&mut cx, &mut h.rt.g, Site::Thing(s, LayerKind::Own), &group, None);
        }
        h.rt.end_task(&mut *h.host);
    };
    type_text(&mut h, "a", false);
    // The last `group-history` of the merged step runs before its edit.
    type_text(&mut h, "ab", true);
    change(&mut h, s, Some(HistoryInput::Boundary), "[]");
    change(&mut h, s, None, "[group-history $text by $job, set $text = \"{$text}c\"]");
    assert_eq!(h.state(s, "text"), Value::text("abc"));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "text"), Value::text(""), "the typed step and the later unit are one group");
    assert!(!replay(&mut h, s, false));
    assert!(h.diagnostics().is_empty());
}

/// 04 §4.3 item 5: a different key starts a new group, so two generations
/// in a row stay two steps.
#[test]
fn a_new_history_group_key_starts_a_new_step() {
    let mut h = launch(&[("screens/s.dsn", GROUPED)]);
    let s = h.find("screens/s.dsn#s");
    let unit = h.find("screens/s.dsn#s/unit");
    h.fire(unit, "interaction.pointer.click", Payload::none());
    h.fire(unit, "interaction.pointer.click", Payload::none());
    h.fire(unit, "interaction.pointer.context", Payload::none());
    h.fire(unit, "interaction.pointer.click", Payload::none());
    assert_eq!(h.state(s, "doc"), numbers(&[1.0, 2.0, 3.0]));
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "doc"), numbers(&[1.0, 2.0]), "the second job is its own step");
    assert!(replay(&mut h, s, false));
    assert_eq!(h.state(s, "doc"), numbers(&[]));
    assert!(!replay(&mut h, s, false));
    assert!(h.diagnostics().is_empty());
}
