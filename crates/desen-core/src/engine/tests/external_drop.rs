//! OS text drops through the existing message, runtime and input pipeline.

use super::*;
use crate::value::FileRef;
use desen_frame::{DropInput, DropPhase};

const ROOT: &str = "screens/app.dsn#app";
const TARGET: &str = "screens/app.dsn#app/target";

fn source() -> &'static str {
    r#"thing app
  geometry.size: 300
  state.local: { $value = "", $drops = 0, $bubbles = 0, $locked = false, $active = true }
  state.derived: { $over_target = @target.manipulation.drag-over, $over_root = self.manipulation.drag-over }
  accessibility.label: "Drop region"
  manipulation.droppable.accepts: [plain-text]
  manipulation.droppable.drop: increment $bubbles

  thing target
    geometry.size: 100
    accessibility.label: "Drop target"
    manipulation.editable: not $locked
    existence.enabled: $active
    manipulation.droppable.accepts: [plain-text]
    manipulation.droppable.drop: [set $value = event.text ?? "", increment $drops]
"#
}

fn dropped(engine: &mut Engine, t: f64, id: u64, phase: DropPhase, value: &str) -> TickOutput {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Drop(DropInput {
                phase,
                position: Point { x: 20.0, y: 20.0 },
                offered: Vec::new(),
                modifiers: Modifiers::default(),
                files: Vec::new(),
                text: Some(value.into()),
            }),
        }),
    });
    let out = tick(engine, t + 0.5);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
}

fn over(engine: &mut Engine, identity: &str) -> Value {
    engine
        .state(ROOT, if identity == TARGET { "over_target" } else { "over_root" })
        .expect("the actual authored drop readout")
}

#[test]
fn external_text_drop_targets_the_deepest_accepting_thing_and_bubbles() {
    let mut engine = running_app(source());
    let out = dropped(&mut engine, 10.0, 1, DropPhase::Drop, "Dropped");
    assert_eq!(engine.state(ROOT, "value"), Some(text("Dropped")));
    assert_eq!(engine.state(ROOT, "drops"), Some(n(1.0)));
    assert_eq!(engine.state(ROOT, "bubbles"), Some(n(1.0)));
    assert_eq!(
        out.inputs,
        [InputResult { id: 1, consumed: true, text_input: false, native_drag_ready: false }]
    );
    assert_eq!(over(&mut engine, TARGET), Value::Boolean(false));
}

#[test]
fn external_text_drag_over_tracks_one_target_and_leaves_cleanly() {
    let mut engine = running_app(source());
    dropped(&mut engine, 10.0, 1, DropPhase::Enter, "Text");
    assert_eq!(over(&mut engine, TARGET), Value::Boolean(true));
    assert_eq!(over(&mut engine, ROOT), Value::Boolean(false));
    dropped(&mut engine, 11.0, 2, DropPhase::Leave, "Text");
    assert_eq!(over(&mut engine, TARGET), Value::Boolean(false));
    assert_eq!(engine.state(ROOT, "drops"), Some(n(0.0)));
}

#[test]
fn external_text_drop_uses_line_input_normalization_and_keeps_pointer_receipts_false() {
    let source = r#"thing app
  geometry.size: 300
  state.local: { $value = "" }

  thing target
    geometry.size: 100
    input.type: line
    input.value: $value
    accessibility.label: "Text"
"#;
    let mut engine = running_app(source);
    let out = dropped(&mut engine, 10.0, 1, DropPhase::Drop, "a\r\nb");
    assert_eq!(engine.state(ROOT, "value"), Some(text("a b")));
    assert_eq!(
        out.inputs,
        [InputResult { id: 1, consumed: true, text_input: false, native_drag_ready: false }]
    );
    assert_eq!(engine.focused(), engine.find(TARGET));
}

#[test]
fn external_text_drop_rechecks_lock_and_disabled_state_between_queued_inputs() {
    for change in ["set $locked = true", "set $active = false"] {
        let source = source()
            .replace("increment $drops]", &format!("increment $drops, {change}]"))
            .replace("\n  manipulation.droppable.accepts: [plain-text]\n", "\n");
        let mut engine = running_app(&source);
        for (id, value) in [(1, "First"), (2, "Second")] {
            engine.send(Message {
                t: 10.0 + id as f64,
                body: MessageBody::Input(Input {
                    id,
                    kind: InputKind::Drop(DropInput {
                        phase: DropPhase::Drop,
                        position: Point { x: 20.0, y: 20.0 },
                        offered: Vec::new(),
                        modifiers: Modifiers::default(),
                        files: Vec::new(),
                        text: Some(value.into()),
                    }),
                }),
            });
        }
        let out = tick(&mut engine, 13.0);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(engine.state(ROOT, "value"), Some(text("First")), "{change}");
        assert_eq!(engine.state(ROOT, "drops"), Some(n(1.0)), "{change}");
        assert!(!out.inputs.iter().find(|input| input.id == 2).unwrap().consumed);
    }
}

#[test]
fn external_text_drag_over_clears_when_the_design_locks_the_target() {
    let source = source().replace("\n  manipulation.droppable.accepts: [plain-text]\n", "\n")
        .replace("  manipulation.droppable.drop: increment $bubbles", "  manipulation.droppable.drop: increment $bubbles\n  interaction.keyboard.key(\"l\"): set $locked = true");
    let mut engine = running_app(&source);
    dropped(&mut engine, 10.0, 1, DropPhase::Enter, "Text");
    assert_eq!(over(&mut engine, TARGET), Value::Boolean(true));
    engine.send(key(11.0, 2, "l", false));
    tick(&mut engine, 11.5);
    assert_eq!(over(&mut engine, TARGET), Value::Boolean(false));
}

fn files_source() -> &'static str {
    r#"thing app
  geometry.size: 300
  state.local: { $files: list<file> = [], $drops = 0 }
  accessibility.label: "Files"
  manipulation.droppable.accepts: [files]
  manipulation.droppable.drop: [set $files = event.files, increment $drops]
"#
}

fn drop_file(engine: &mut Engine, time: f64, id: u64, file: desen_frame::File) -> TickOutput {
    engine.send(Message {
        t: time,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Drop(DropInput {
                offered: Vec::new(),
                modifiers: Modifiers::default(),
                phase: DropPhase::Drop,
                position: Point { x: 20.0, y: 20.0 },
                files: vec![file],
                text: None,
            }),
        }),
    });
    tick(engine, time + 0.5)
}

fn stored_file(engine: &mut Engine) -> FileRef {
    let Some(Value::List(files)) = engine.state(ROOT, "files") else { panic!("actual file list") };
    assert_eq!(files.len(), 1, "the real dropped file reaches the native event");
    let Value::File(file) = &files[0] else { panic!("a file is a capability, not metadata") };
    file.clone()
}

#[test]
fn external_file_drop_preserves_real_bytes_and_the_existing_grant_identity() {
    let mut engine = running_app(files_source());
    let input = desen_frame::File {
        reference: 41,
        name: "pixel.bin".into(),
        mime_type: "application/octet-stream".into(),
        size: 4,
        bytes: Some(vec![0, 1, 127, 255]),
    };
    let first = drop_file(&mut engine, 10.0, 1, input.clone());
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let file = stored_file(&mut engine);
    assert_eq!(file.name(), "pixel.bin");
    assert_eq!(file.mime_type(), "application/octet-stream");
    assert_eq!(file.size(), 4);
    assert_eq!(file.bytes(), Some([0, 1, 127, 255].as_slice()));
    let second = drop_file(&mut engine, 12.0, 2, input.clone());
    assert!(second.diagnostics.is_empty(), "{:?}", second.diagnostics);
    assert!(FileRef::ptr_eq(&file, &stored_file(&mut engine)), "one existing real grant");
    assert_eq!(engine.state(ROOT, "drops"), Some(n(2.0)));
    let mut changed = input;
    changed.bytes = Some(vec![4, 3, 2, 1]);
    let refused = drop_file(&mut engine, 14.0, 3, changed);
    assert!(
        refused.diagnostics.iter().any(|d| d.code == "R7303"),
        "changed grant: {:?}",
        refused.diagnostics
    );
    assert!(FileRef::ptr_eq(&file, &stored_file(&mut engine)));
    assert_eq!(engine.state(ROOT, "drops"), Some(n(2.0)));
}

#[test]
fn external_file_drop_rejects_actual_size_mismatch_before_dispatch() {
    let mut engine = running_app(files_source());
    let refused = drop_file(
        &mut engine,
        10.0,
        1,
        desen_frame::File {
            reference: 42,
            name: "bad.bin".into(),
            mime_type: "application/octet-stream".into(),
            size: 9,
            bytes: Some(vec![1, 2, 3]),
        },
    );
    assert!(
        refused.diagnostics.iter().any(|d| d.code == "R7303"),
        "size mismatch: {:?}",
        refused.diagnostics
    );
    assert_eq!(engine.state(ROOT, "drops"), Some(n(0.0)));
    assert_eq!(engine.state(ROOT, "files"), Some(Value::list(Vec::new())));
}

#[test]
fn a_text_drop_rechecks_readonly_after_its_handler_before_the_input_default() {
    let source = r#"thing app
  geometry.size: 300
  state.local: { $value = "kept", $drops = 0, $readonly = false }

  thing target
    geometry.size: 100
    input.type: line
    input.value: $value
    input.readonly: $readonly
    accessibility.label: "Text"
    manipulation.droppable.accepts: [plain-text]
    manipulation.droppable.drop: [increment $drops, set $readonly = true]
"#;
    let mut engine = running_app(source);
    dropped(&mut engine, 10.0, 1, DropPhase::Drop, "replacement");
    assert_eq!(engine.state(ROOT, "drops"), Some(n(1.0)));
    assert_eq!(engine.state(ROOT, "value"), Some(text("kept")));
}
