//! TX13 ordinary selectable content through normal public Core messages.
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::Value;
use desen_frame::{
    ClipboardCommand, ClipboardInput, DragEffect, Input, InputKind, Launch, Load, Message, MessageBody,
    Modifiers, Point, PointerButton, PointerInput, PointerPhase, PointerType, Request, TickOutput, Viewport,
};
use std::rc::Rc;
const ROOT: &str = "screens/app.dsn#app";

struct Window {
    engine: Engine,
    now: f64,
    next: u64,
}
impl Window {
    fn new(first: &str, reading_order: bool) -> Result<Self, String> {
        Self::for_shell(first, reading_order, None)
    }
    fn for_shell(
        first: &str,
        reading_order: bool,
        shell: Option<desen_frame::ShellKind>,
    ) -> Result<Self, String> {
        let (a, b) = if reading_order { (1, 0) } else { (0, 1) };
        let source = format!(
            r#"thing app
  geometry.size.width: 400
  geometry.size.height: 220
  layout.flow: free
  structure.screen: true
  content.text.selection.scope: true
  state.local: {{ $received: text? }}
  state.derived: {{ $firstRange = @first.content.text.selection.range, $secondRange = @second.content.text.selection.range }}

  thing first
    geometry.position.x: 20
    geometry.position.y: 20
    geometry.size.width: 180
    geometry.size.height: 30
    content.text.font: mono
    content.text.size: 18
    content.text.value: "{first}"
    content.text.selection.enabled: true
    content.text.selection.color: #1265AB
    accessibility.reading-order: {a}

  thing second
    geometry.position.x: 20
    geometry.position.y: 70
    geometry.size.width: 180
    geometry.size.height: 30
    content.text.font: mono
    content.text.size: 18
    content.text.value: "beta"
    content.text.selection.enabled: true
    accessibility.reading-order: {b}

  thing receiver
    geometry.position.x: 250
    geometry.position.y: 120
    geometry.size.width: 100
    geometry.size.height: 50
    manipulation.droppable.accepts: [plain-text]
    manipulation.droppable.drop: set $received = event.text
    accessibility.label: "Text receiver"
"#
        );
        let manifest = "desen 1\n\npackage test/window-selection\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
        let archive = Archive::from_entries(vec![
            Entry { path: "package.dsn".into(), bytes: manifest.as_bytes().to_vec() },
            Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
        ])
        .map_err(|e| e.to_string())?
        .to_bytes();
        let mut engine = Engine::new();
        let Reply::Load(loaded) = engine
            .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
        else {
            return Err("normal Core did not answer Load".into());
        };
        assert!(loaded.ok, "the real fixture must load: {loaded:#?}");
        let mut environment = default_environment();
        if let Some(shell) = shell {
            environment.shell = shell;
        }
        environment.viewport =
            Viewport { width: 400.0, height: 220.0, safe_area: environment.viewport.safe_area };
        engine.send(Message {
            t: 1.0,
            body: MessageBody::Launch(Launch {
                seed: 7,
                environment,
                storage: Vec::new(),
                deep_link: None,
                cursors: Vec::new(),
            }),
        });
        let mut window = Self { engine, now: 2.0, next: 1 };
        window.tick()?;
        Ok(window)
    }
    fn tick(&mut self) -> Result<TickOutput, String> {
        let Reply::Tick(out) = self.engine.send(Message { t: self.now, body: MessageBody::Tick }) else {
            return Err("normal Core did not answer Tick".into());
        };
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        Ok(*out)
    }
    fn input(&mut self, kind: InputKind) -> Result<TickOutput, String> {
        self.now += 10.0;
        let id = self.next;
        self.next += 1;
        self.engine.send(Message { t: self.now, body: MessageBody::Input(Input { id, kind }) });
        self.now += 0.01;
        self.tick()
    }
    fn point(&self, name: &str, end: bool) -> Result<Point, String> {
        let identity = format!("{ROOT}/{name}");
        let thing = self.engine.find(&identity).ok_or_else(|| format!("no actual thing {identity}"))?;
        let bounds = self.engine.bounds(thing).ok_or_else(|| format!("no actual bounds {identity}"))?;
        Ok(Point {
            x: (if end { bounds.x + bounds.width - 1.0 } else { bounds.x + 1.0 }) as f32,
            y: (bounds.y + bounds.height / 2.0) as f32,
        })
    }
    fn pointer(&mut self, phase: PointerPhase, kind: PointerType, at: Point) -> Result<TickOutput, String> {
        self.input(InputKind::Pointer(PointerInput {
            kind: phase,
            pointer: 1,
            pointer_type: kind,
            button: matches!(phase, PointerPhase::Down | PointerPhase::Up).then_some(PointerButton::Primary),
            buttons: if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
                Vec::new()
            } else {
                vec![PointerButton::Primary]
            },
            position: at,
            pressure: 0.5,
            modifiers: Modifiers::default(),
        }))
    }
    fn range(&mut self, name: &str) -> Option<Value> {
        self.engine.state(ROOT, name)
    }
    fn copy(&mut self) -> Result<Option<String>, String> {
        let out = self.input(InputKind::Clipboard(ClipboardInput {
            command: ClipboardCommand::Copy,
            text: None,
            files: Vec::new(),
        }))?;
        Ok(out.requests.into_iter().find_map(|r| match r {
            Request::ClipboardWrite { text } => Some(text),
            _ => None,
        }))
    }
    fn select(&mut self, from: &str, to: &str, kind: PointerType) -> Result<(), String> {
        let a = self.point(from, false)?;
        let b = self.point(to, true)?;
        self.pointer(PointerPhase::Down, kind, a)?;
        self.pointer(PointerPhase::Move, kind, b)?;
        self.pointer(PointerPhase::Up, kind, b)?;
        Ok(())
    }
}
fn range(start: f64, end: f64) -> Value {
    Value::record(
        vec![(Rc::from("start"), Value::Number(start)), (Rc::from("end"), Value::Number(end))]
            .into_iter()
            .collect(),
    )
}

#[test]
fn ordinary_window_text_selects_real_graphemes_and_copies_without_an_input() -> Result<(), String> {
    for kind in [PointerType::Mouse, PointerType::Pen] {
        let mut window = Window::new("á👨‍👩‍👧‍👦b", false)?;
        window.select("first", "first", kind)?;
        assert_eq!(
            window.range("firstRange"),
            Some(range(0.0, 3.0)),
            "TX13 range is graphemes, not UTF8 bytes or code points"
        );
        assert_eq!(window.copy()?, Some("á👨‍👩‍👧‍👦b".into()));
        assert!(window.engine.focused().is_none(), "ordinary selection creates no text input/editor");
    }
    Ok(())
}
#[test]
fn window_selection_scope_uses_native_reading_order_for_ranges_and_copy() -> Result<(), String> {
    let mut window = Window::new("alpha", true)?;
    // Actual reading-order beta→alpha differs from source and physical vertical order.
    window.select("second", "first", PointerType::Mouse)?;
    assert_eq!(window.range("firstRange"), Some(range(0.0, 5.0)));
    assert_eq!(window.range("secondRange"), Some(range(0.0, 4.0)));
    assert_eq!(window.copy()?, Some("beta\nalpha".into()));
    Ok(())
}
#[test]
fn ordinary_selected_text_keeps_the_range_for_native_copy_drag_and_short_click() -> Result<(), String> {
    let mut window = Window::for_shell("alpha", false, Some(desen_frame::ShellKind::Native))?;
    window.select("first", "first", PointerType::Mouse)?;
    assert_eq!(window.range("firstRange"), Some(range(0.0, 5.0)), "actual window selection exists first");
    window.now += 1000.0;
    window.tick()?;
    let mut inside = window.point("first", false)?;
    inside.x += 4.0;
    window.pointer(PointerPhase::Down, PointerType::Mouse, inside)?;
    assert_eq!(
        window.range("firstRange"),
        Some(range(0.0, 5.0)),
        "selected ordinary text also defers collapse"
    );
    let out =
        window.pointer(PointerPhase::Move, PointerType::Mouse, Point { x: inside.x + 30.0, ..inside })?;
    let offer = out
        .requests
        .iter()
        .find_map(|r| match r {
            Request::DragOffer(o) => Some(o),
            _ => None,
        })
        .ok_or("selected text did not make a real native offer")?;
    assert_eq!(offer.effect, DragEffect::Copy);
    assert_eq!(offer.text.as_deref(), Some("alpha"));
    window.pointer(PointerPhase::Move, PointerType::Mouse, Point { x: 280.0, y: 140.0 })?;
    window.pointer(PointerPhase::Up, PointerType::Mouse, Point { x: 280.0, y: 140.0 })?;
    assert_eq!(window.engine.state(ROOT, "received"), Some(Value::Text(Rc::from("alpha"))));
    window.now += 1000.0;
    window.tick()?;
    window.pointer(PointerPhase::Down, PointerType::Mouse, inside)?;
    window.pointer(PointerPhase::Up, PointerType::Mouse, inside)?;
    assert_eq!(
        window.range("firstRange"),
        Some(Value::None),
        "a short ordinary click leaves only its new anchor"
    );
    Ok(())
}

/// Finds the real native interaction circles in the ordinary public Frame,
/// applying the actual layer matrices instead of inventing a handle position.
fn window_handle_centers(frame: &desen_frame::Frame) -> Vec<Point> {
    fn mul(a: [f32; 9], b: [f32; 9]) -> [f32; 9] {
        std::array::from_fn(|i| (0..3).map(|k| a[i / 3 * 3 + k] * b[k * 3 + i % 3]).sum())
    }
    fn walk(layer: &desen_frame::Layer, parent: [f32; 9], out: &mut Vec<Point>) {
        let matrix = mul(parent, layer.transform);
        let diameter = desen_core::interaction::constants::TOUCH_SELECTION_HANDLE_VIEWPORT_PX as f32;
        for part in &layer.parts {
            match &part.kind {
                desen_frame::PartKind::Layer(child) => walk(child, matrix, out),
                desen_frame::PartKind::Rect(rect)
                    if rect.bounds.width == diameter
                        && rect.bounds.height == diameter
                        && rect.radii.iter().all(|r| r.x == diameter / 2.0 && r.y == diameter / 2.0) =>
                {
                    let x = rect.bounds.x + diameter / 2.0;
                    let y = rect.bounds.y + diameter / 2.0;
                    let w = matrix[6] * x + matrix[7] * y + matrix[8];
                    out.push(Point {
                        x: (matrix[0] * x + matrix[1] * y + matrix[2]) / w,
                        y: (matrix[3] * x + matrix[4] * y + matrix[5]) / w,
                    });
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&frame.root, desen_frame::IDENTITY, &mut out);
    out
}

#[test]
fn ordinary_touch_long_press_uses_real_word_handles_and_native_callout() -> Result<(), String> {
    let mut window = Window::new("alpha", false)?;
    let at = window.point("first", false)?;
    window.pointer(PointerPhase::Down, PointerType::Touch, at)?;
    window.now += desen_core::interaction::constants::LONG_PRESS_MS + 1.0;
    let out = window.tick()?;
    assert_eq!(window.range("firstRange"), Some(range(0.0, 5.0)), "real long-press selects its word");
    assert!(window.engine.focused().is_none(), "ordinary selection creates no TextInput session");
    let frame = out.frame.as_ref().ok_or("selection change did not produce its actual Frame")?;
    assert_eq!(window_handle_centers(frame).len(), 2, "both actual shared-plane circles are painted");
    let token = out
        .requests
        .iter()
        .find_map(|request| match request {
            Request::EditMenu { kind: desen_frame::EditMenuKind::Callout, commands, token, .. } => {
                assert_eq!(commands, &[desen_frame::EditCommand::Copy, desen_frame::EditCommand::SelectAll]);
                Some(*token)
            }
            _ => None,
        })
        .ok_or("ordinary long-press did not ask for the native selection callout")?;
    window.pointer(PointerPhase::Up, PointerType::Touch, at)?;
    assert_eq!(window.copy()?, Some("alpha".into()));
    let expanded = window.input(InputKind::SelectAll { token: Some(token) })?;
    assert_eq!(window.range("firstRange"), Some(range(0.0, 5.0)));
    assert_eq!(window.range("secondRange"), Some(range(0.0, 4.0)));
    let frame = expanded.frame.as_ref().ok_or("scope expansion did not produce its actual Frame")?;
    let mut circles = window_handle_centers(frame);
    assert_eq!(circles.len(), 2, "cross-thing endpoints keep both global handle slots");
    circles.sort_by(|a, b| a.y.total_cmp(&b.y));
    let first_handle = circles[0];
    window.pointer(PointerPhase::Down, PointerType::Touch, first_handle)?;
    let end = window.point("first", true)?;
    window.pointer(PointerPhase::Move, PointerType::Touch, end)?;
    window.pointer(PointerPhase::Up, PointerType::Touch, end)?;
    assert_eq!(window.range("firstRange"), Some(Value::None), "real start handle moved to first text end");
    assert_eq!(
        window.range("secondRange"),
        Some(range(0.0, 4.0)),
        "opposite endpoint remains in its own thing"
    );
    assert_eq!(window.copy()?, Some("beta".into()));
    Ok(())
}

#[test]
fn ordinary_context_menu_token_selects_actual_scope_and_rejects_stale_choice() -> Result<(), String> {
    let mut window = Window::new("alpha", false)?;
    window.select("first", "first", PointerType::Mouse)?;
    let at = window.point("first", false)?;
    let out = window.input(InputKind::Pointer(PointerInput {
        kind: PointerPhase::Down,
        pointer: 2,
        pointer_type: PointerType::Mouse,
        button: Some(PointerButton::Secondary),
        buttons: vec![PointerButton::Secondary],
        position: at,
        pressure: 0.5,
        modifiers: Modifiers::default(),
    }))?;
    let token = out
        .requests
        .iter()
        .find_map(|request| match request {
            Request::EditMenu { kind: desen_frame::EditMenuKind::Menu, commands, token, .. } => {
                assert_eq!(commands, &[desen_frame::EditCommand::Copy, desen_frame::EditCommand::SelectAll]);
                Some(*token)
            }
            _ => None,
        })
        .ok_or("ordinary selectable text did not offer its real native context menu")?;
    window.input(InputKind::Pointer(PointerInput {
        kind: PointerPhase::Up,
        pointer: 2,
        pointer_type: PointerType::Mouse,
        button: Some(PointerButton::Secondary),
        buttons: Vec::new(),
        position: at,
        pressure: 0.0,
        modifiers: Modifiers::default(),
    }))?;
    window.input(InputKind::SelectAll { token: Some(token) })?;
    assert_eq!(window.range("firstRange"), Some(range(0.0, 5.0)));
    assert_eq!(window.range("secondRange"), Some(range(0.0, 4.0)));
    assert_eq!(window.copy()?, Some("alpha\nbeta".into()));
    let elsewhere = window.point("receiver", false)?;
    window.pointer(PointerPhase::Down, PointerType::Mouse, elsewhere)?;
    window.pointer(PointerPhase::Up, PointerType::Mouse, elsewhere)?;
    window.input(InputKind::SelectAll { token: Some(token) })?;
    assert_eq!(window.range("firstRange"), Some(Value::None));
    assert_eq!(
        window.range("secondRange"),
        Some(Value::None),
        "consumed/retired menu token cannot restore selection"
    );
    Ok(())
}

fn selection_source_window() -> Result<Window, String> {
    let host_manifest =
        "desen 1\n\npackage test/selection-host\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let child_manifest =
        "desen 1\n\npackage test/selection-child\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: inner\n";
    let host = r#"thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 220
  layout.flow: free
  state.derived: { $errors: list<desen::Diagnostic> = @preview.structure.package.diagnostics, $hostRange = @hosttext.content.text.selection.range }

  thing preview
    geometry.position.x: 20
    geometry.position.y: 20
    geometry.size.width: 150
    geometry.size.height: 60
    structure.package.source: "test/selection-child@0.1.0"

  thing hosttext
    geometry.position.x: 220
    geometry.position.y: 30
    geometry.size.width: 150
    geometry.size.height: 60
    content.text.font: mono
    content.text.size: 18
    content.text.value: "host"
    content.text.selection.enabled: true
    content.text.selection.color: #F01B77
"#;
    let child = r#"thing inner
  structure.screen: true
  geometry.size.width: 150
  geometry.size.height: 60
  content.text.font: mono
  content.text.size: 18
  content.text.value: "alpha"
  content.text.selection.enabled: true
  content.text.selection.color: #1265AB
"#;
    let entries = [
        ("package.dsn", host_manifest),
        ("screens/app.dsn", host),
        ("embedded/test/selection-child@0.1.0/package.dsn", child_manifest),
        ("embedded/test/selection-child@0.1.0/screens/inner.dsn", child),
    ]
    .into_iter()
    .map(|(path, source)| Entry { path: path.into(), bytes: source.as_bytes().to_vec() })
    .collect();
    let archive = Archive::from_entries(entries).map_err(|error| error.to_string())?.to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        return Err("normal Source fixture did not answer Load".into());
    };
    assert!(load.ok, "normal Source fixture must load before the retirement assertion: {load:#?}");
    let mut environment = default_environment();
    environment.viewport =
        Viewport { width: 400.0, height: 220.0, safe_area: environment.viewport.safe_area };
    engine.send(Message {
        t: 1.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let mut window = Window { engine, now: 2.0, next: 1 };
    window.tick()?;
    window.now += 1.0;
    window.tick()?;
    assert!(
        matches!(window.engine.state(ROOT, "errors"), Some(Value::List(errors)) if errors.is_empty()),
        "the real child must be valid/ready; a Source admission error is not retirement RED"
    );
    assert_eq!(window.engine.embedded_frames().count(), 1, "a genuine isolated native child frame exists");
    Ok(window)
}

fn child_selection_marks(frame: &desen_frame::Frame) -> usize {
    fn count(layer: &desen_frame::Layer) -> usize {
        layer
            .parts
            .iter()
            .map(|part| match &part.kind {
                desen_frame::PartKind::Layer(child) => count(child),
                desen_frame::PartKind::Rect(rect) => usize::from(matches!(
                    &rect.fill,
                    Some(desen_frame::Paint::Solid(desen_frame::Rgba8 { r: 18, g: 101, b: 171, a: 255 }))
                )),
                _ => 0,
            })
            .sum()
    }
    count(&frame.root)
}

#[test]
fn old_native_source_selection_retires_in_the_same_host_input_frame() -> Result<(), String> {
    for touch in [false, true] {
        let mut window = selection_source_window()?;
        let start = window.point("preview", false)?;
        let end = window.point("preview", true)?;
        let kind = if touch { PointerType::Touch } else { PointerType::Mouse };
        let down = window.pointer(PointerPhase::Down, kind, start)?;
        let selected = if touch {
            window.now += desen_core::interaction::constants::LONG_PRESS_MS + 1.0;
            window.tick()?
        } else {
            window.pointer(PointerPhase::Move, kind, end)?
        };
        let up = window.pointer(PointerPhase::Up, kind, if touch { start } else { end })?;
        let mut retained =
            up.frame.or(selected.frame).or(down.frame).ok_or("the actual child selection did not paint")?;
        assert!(child_selection_marks(&retained) > 0, "real child A selection exists before revocation");
        if touch {
            assert_eq!(window_handle_centers(&retained).len(), 2, "real child A owns its two circles");
        }
        assert!(
            window.engine.focused().is_none(),
            "ordinary selection does not disguise a focus-change proof"
        );
        let host_start = window.point("hosttext", false)?;
        let out = window.pointer(PointerPhase::Down, PointerType::Mouse, host_start)?;
        if let Some(frame) = out.frame {
            retained = frame;
        }
        assert_eq!(
            child_selection_marks(&retained),
            0,
            "same input-driven window Frame retires A even when its runtime/focus otherwise stayed unchanged"
        );
        assert!(
            window_handle_centers(&retained).is_empty(),
            "retired child handles cannot survive in a cached Source frame"
        );
        let host_end = window.point("hosttext", true)?;
        window.pointer(PointerPhase::Move, PointerType::Mouse, host_end)?;
        window.pointer(PointerPhase::Up, PointerType::Mouse, host_end)?;
        assert_eq!(
            window.engine.state(ROOT, "hostRange"),
            Some(range(0.0, 4.0)),
            "retiring A must preserve the newer host B selection lease"
        );
    }
    Ok(())
}

#[test]
fn empty_final_window_selection_endpoint_keeps_its_real_touch_handle() -> Result<(), String> {
    let mut window = Window::new("alpha", false)?;
    let first = window.point("first", false)?;
    window.pointer(PointerPhase::Down, PointerType::Touch, first)?;
    window.now += desen_core::interaction::constants::LONG_PRESS_MS + 1.0;
    let word = window.tick()?;
    assert_eq!(window.range("firstRange"), Some(range(0.0, 5.0)), "real long-press word setup");
    let token = word
        .requests
        .iter()
        .find_map(|request| match request {
            Request::EditMenu { kind: desen_frame::EditMenuKind::Callout, token, .. } => Some(*token),
            _ => None,
        })
        .ok_or("real word selection did not produce its native Callout token")?;
    window.pointer(PointerPhase::Up, PointerType::Touch, first)?;
    let expanded = window.input(InputKind::SelectAll { token: Some(token) })?;
    assert_eq!(window.range("firstRange"), Some(range(0.0, 5.0)));
    assert_eq!(window.range("secondRange"), Some(range(0.0, 4.0)));
    let frame = expanded.frame.as_ref().ok_or("scope selection did not produce its actual Frame")?;
    let mut handles = window_handle_centers(frame);
    assert_eq!(handles.len(), 2, "both real endpoints exist before the empty-final case");
    handles.sort_by(|a, b| a.y.total_cmp(&b.y));
    let end_handle = handles[1];
    window.pointer(PointerPhase::Down, PointerType::Touch, end_handle)?;
    // Delivered finger coordinates stay ordinary viewport coordinates. The
    // shared native owner preserves its actual finger-minus-caret offset and
    // projects an outside-row miss to this same moving endpoint's Paragraph.
    let second_start = window.point("second", false)?;
    let empty = window.pointer(PointerPhase::Move, PointerType::Touch, second_start)?;
    window.pointer(PointerPhase::Up, PointerType::Touch, second_start)?;
    assert_eq!(window.range("firstRange"), Some(range(0.0, 5.0)), "the first anchor remains unchanged");
    assert_eq!(window.range("secondRange"), Some(Value::None), "an empty public final part is none");
    let frame = empty.frame.as_ref().ok_or("endpoint change did not produce its actual Frame")?;
    let mut handles = window_handle_centers(frame);
    assert_eq!(handles.len(), 2, "the real empty final endpoint still owns its native circle");
    handles.sort_by(|a, b| a.y.total_cmp(&b.y));
    let empty_end_handle = handles[1];
    window.pointer(PointerPhase::Down, PointerType::Touch, empty_end_handle)?;
    let second_end = window.point("second", true)?;
    let restored = window.pointer(PointerPhase::Move, PointerType::Touch, second_end)?;
    window.pointer(PointerPhase::Up, PointerType::Touch, second_end)?;
    assert_eq!(window.range("firstRange"), Some(range(0.0, 5.0)));
    assert_eq!(
        window.range("secondRange"),
        Some(range(0.0, 4.0)),
        "the same real empty end handle expands back"
    );
    let frame = restored.frame.as_ref().ok_or("restored endpoint did not produce its actual Frame")?;
    assert_eq!(window_handle_centers(frame).len(), 2);
    assert_eq!(window.copy()?, Some("alpha\nbeta".into()));
    Ok(())
}
