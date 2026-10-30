//! The approved selected-text press rule through normal public Core APIs.
use std::rc::Rc;

use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::Value;
use desen_frame::{
    DragEffect, Input, InputKind, KeyInput, KeyPhase, Launch, Load, Message, MessageBody, Modifiers, Point,
    PointerButton, PointerInput, PointerPhase, PointerType, Request, TextEvent, TextInputPhase,
    TextInputSession, TextRange, TickOutput, Viewport,
};

const ROOT: &str = "screens/app.dsn#app";
const SELECTED: TextRange = TextRange { start: 6, end: 10 };

struct Field {
    engine: Engine,
    now: f64,
    next: u64,
    session: Option<TextInputSession>,
}

impl Field {
    fn new(rules: &str) -> Result<Self, String> {
        Self::for_shell(rules, None)
    }

    fn for_shell(rules: &str, shell: Option<desen_frame::ShellKind>) -> Result<Self, String> {
        let source = format!(
            r#"thing app
  geometry.size.width: 420
  geometry.size.height: 240
  layout.flow: free
  structure.screen: true
  state.local: {{ $value: text = "alpha beta gamma", $events: list<text> = [], $received: text? }}
  state.derived: {{ $payloadOver = @payloadtarget.manipulation.drag-over, $plainOver = @plaintarget.manipulation.drag-over }}

  thing field
    geometry.position.x: 20
    geometry.position.y: 20
    geometry.size.width: 240
    geometry.size.height: 42
    layout.distribution.padding: 8
    content.text.font: mono
    content.text.size: 18
    input.type: line
    input.value: $value
    accessibility.label: "Note"
    manipulation.draggable.start: set $events = concat($events, ["start"])
    manipulation.draggable.end: set $events = concat($events, ["end"])
    interaction.pointer.click: set $events = concat($events, ["click"])
{rules}
  thing payloadtarget
    geometry.position.x: 280
    geometry.position.y: 20
    geometry.size.width: 100
    geometry.size.height: 50
    manipulation.droppable.accepts: [payload]
    accessibility.label: "Payload receiver"

  thing plaintarget
    geometry.position.x: 280
    geometry.position.y: 100
    geometry.size.width: 100
    geometry.size.height: 50
    manipulation.droppable.accepts: [plain-text]
    manipulation.droppable.drop: [set $received = event.text, set $events = concat($events, ["drop"])]
    accessibility.label: "Text receiver"
"#
        );
        let manifest =
            "desen 1\n\npackage test/selected-text\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
        let archive = Archive::from_entries(vec![
            Entry { path: "package.dsn".into(), bytes: manifest.as_bytes().to_vec() },
            Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
        ])
        .map_err(|error| error.to_string())?
        .to_bytes();
        let mut engine = Engine::new();
        let Reply::Load(loaded) = engine
            .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
        else {
            return Err("the normal Core did not answer Load".into());
        };
        assert!(loaded.ok, "the authored fixture must load: {loaded:#?}");
        let mut environment = default_environment();
        if let Some(shell) = shell {
            environment.shell = shell;
        }
        environment.viewport =
            Viewport { width: 420.0, height: 240.0, safe_area: environment.viewport.safe_area };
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
        let mut field = Self { engine, now: 2.0, next: 1, session: None };
        field.tick()?;
        // Actual keyboard focus works even when a later pointer press is prevented.
        field.input(InputKind::Key(KeyInput {
            kind: KeyPhase::Down,
            key: "Tab".into(),
            physical: "Tab".into(),
            text: None,
            repeat: false,
            modifiers: Modifiers::default(),
            clipboard: None,
        }))?;
        field.input(InputKind::Key(KeyInput {
            kind: KeyPhase::Up,
            key: "Tab".into(),
            physical: "Tab".into(),
            text: None,
            repeat: false,
            modifiers: Modifiers::default(),
            clipboard: None,
        }))?;
        assert!(field.session.is_some(), "real Tab focus opens the text session");
        Ok(field)
    }

    fn tick(&mut self) -> Result<TickOutput, String> {
        let Reply::Tick(out) = self.engine.send(Message { t: self.now, body: MessageBody::Tick }) else {
            return Err("the normal Core did not answer Tick".into());
        };
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        for request in &out.requests {
            if let Request::TextInput(session) = request {
                self.session = (session.phase != TextInputPhase::Close).then(|| session.clone());
            }
        }
        Ok(*out)
    }

    fn input(&mut self, kind: InputKind) -> Result<(u64, TickOutput), String> {
        self.now += 10.0;
        let id = self.next;
        self.next += 1;
        self.engine.send(Message { t: self.now, body: MessageBody::Input(Input { id, kind }) });
        self.now += 0.01;
        Ok((id, self.tick()?))
    }

    fn pointer(
        &mut self,
        phase: PointerPhase,
        kind: PointerType,
        point: Point,
        shift: bool,
    ) -> Result<(u64, TickOutput), String> {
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
            position: point,
            pressure: 0.5,
            modifiers: Modifiers { shift, ..Modifiers::default() },
        }))
    }

    fn select(&mut self, start: u32, end: u32) -> Result<TextInputSession, String> {
        self.input(InputKind::Text(TextEvent::Select { range: TextRange { start, end } }))?;
        self.session.clone().ok_or_else(|| "the actual focused text session is absent".into())
    }

    fn inside(&mut self) -> Result<Point, String> {
        let from = self.select(6, 6)?.caret;
        let to = self.select(10, 10)?.caret;
        self.select(6, 10)?;
        Ok(Point { x: (from.x + to.x) / 2.0, y: from.y + from.height / 2.0 })
    }

    fn range(&self) -> Result<TextRange, String> {
        self.session
            .as_ref()
            .map(|session| session.selection)
            .ok_or_else(|| "the actual focused text session is absent".into())
    }
}

fn words(words: &[&str]) -> Value {
    Value::list(words.iter().map(|word| Value::Text(Rc::from(*word))).collect())
}

#[test]
fn selected_input_preserves_mouse_pen_range_and_drags_its_real_plain_text() -> Result<(), String> {
    for kind in [PointerType::Mouse, PointerType::Pen] {
        let mut field = Field::for_shell("", Some(desen_frame::ShellKind::Native))?;
        let inside = field.inside()?;
        let (down_id, down) = field.pointer(PointerPhase::Down, kind, inside, false)?;
        assert_eq!(field.range()?, SELECTED, "a selected press waits for drag or simple release");
        assert!(!down.requests.iter().any(|request| matches!(request, Request::DragOffer(_))));
        let (_, moved) =
            field.pointer(PointerPhase::Move, kind, Point { x: inside.x + 30.0, ..inside }, false)?;
        let offer = moved
            .requests
            .iter()
            .find_map(|request| match request {
                Request::DragOffer(offer) => Some(offer),
                _ => None,
            })
            .ok_or("real SLOP crossing did not offer the selected text")?;
        assert_eq!(offer.input, down_id);
        assert_eq!(offer.effect, DragEffect::Copy);
        assert_eq!(offer.text.as_deref(), Some("beta"));
        assert!(offer.files.is_empty());
        assert_eq!(field.range()?, SELECTED, "dragging never rewrites the selection endpoints");
        field.pointer(PointerPhase::Move, kind, Point { x: 300.0, y: 40.0 }, false)?;
        assert_eq!(
            field.engine.state(ROOT, "payloadOver"),
            Some(Value::Boolean(false)),
            "M2 text selection is not payload-kind"
        );
        field.pointer(PointerPhase::Move, kind, Point { x: 300.0, y: 120.0 }, false)?;
        assert_eq!(field.engine.state(ROOT, "plainOver"), Some(Value::Boolean(true)));
        field.pointer(PointerPhase::Up, kind, Point { x: 300.0, y: 120.0 }, false)?;
        assert_eq!(field.engine.state(ROOT, "received"), Some(Value::Text(Rc::from("beta"))));
        assert_eq!(field.engine.state(ROOT, "events"), Some(words(&["start", "drop", "end"])));
        assert_eq!(
            field.engine.state(ROOT, "value"),
            Some(Value::Text(Rc::from("alpha beta gamma"))),
            "Copy never deletes source text"
        );
    }
    Ok(())
}

#[test]
fn selected_input_simple_click_and_cancel_keep_existing_selection_rules() -> Result<(), String> {
    let mut field = Field::new("")?;
    let inside = field.inside()?;
    field.pointer(PointerPhase::Down, PointerType::Mouse, inside, false)?;
    assert_eq!(field.range()?, SELECTED, "the short click must not collapse on Down");
    let (_, up) = field.pointer(PointerPhase::Up, PointerType::Mouse, inside, false)?;
    let caret = field.range()?;
    assert_eq!(caret.start, caret.end, "ordinary simple release places the caret");
    assert!(caret.start >= 6 && caret.start <= 10);
    assert!(!up.requests.iter().any(|request| matches!(request, Request::DragOffer(_))));
    assert_eq!(field.engine.state(ROOT, "events"), Some(words(&["click"])));

    // Cancellation is not an ordinary click and never performs the deferred caret.
    let mut cancelled = Field::new("")?;
    let inside = cancelled.inside()?;
    cancelled.pointer(PointerPhase::Down, PointerType::Pen, inside, false)?;
    cancelled.pointer(PointerPhase::Cancel, PointerType::Pen, inside, false)?;
    assert_eq!(cancelled.range()?, SELECTED);
    assert_eq!(cancelled.engine.state(ROOT, "events"), Some(words(&[])));

    // Existing prevent/shift/multi-click and secure-input owners still decide.
    let mut prevented = Field::new("    interaction.pointer.press: prevent\n")?;
    let inside = prevented.inside()?;
    prevented.pointer(PointerPhase::Down, PointerType::Mouse, inside, false)?;
    let (_, moved) = prevented.pointer(
        PointerPhase::Move,
        PointerType::Mouse,
        Point { x: inside.x + 30.0, ..inside },
        false,
    )?;
    assert_eq!(prevented.range()?, SELECTED);
    assert!(!moved.requests.iter().any(|request| matches!(request, Request::DragOffer(_))));
    prevented.pointer(PointerPhase::Cancel, PointerType::Mouse, inside, false)?;

    let mut shifted = Field::new("")?;
    let inside = shifted.inside()?;
    shifted.pointer(PointerPhase::Down, PointerType::Mouse, inside, true)?;
    let (_, moved) = shifted.pointer(
        PointerPhase::Move,
        PointerType::Mouse,
        Point { x: inside.x + 30.0, ..inside },
        true,
    )?;
    assert!(!moved.requests.iter().any(|request| matches!(request, Request::DragOffer(_))));
    shifted.pointer(PointerPhase::Cancel, PointerType::Mouse, inside, true)?;

    let mut multi = Field::new("")?;
    let inside = multi.inside()?;
    multi.select(0, 16)?;
    multi.pointer(PointerPhase::Down, PointerType::Mouse, inside, false)?;
    multi.pointer(PointerPhase::Up, PointerType::Mouse, inside, false)?;
    multi.select(0, 16)?;
    multi.pointer(PointerPhase::Down, PointerType::Mouse, inside, false)?;
    assert_eq!(multi.range()?, SELECTED, "the second press still selects a word");
    multi.pointer(PointerPhase::Up, PointerType::Mouse, inside, false)?;
    multi.pointer(PointerPhase::Down, PointerType::Mouse, inside, false)?;
    assert_eq!(multi.range()?, TextRange { start: 0, end: 16 }, "the third press still selects a paragraph");
    multi.pointer(PointerPhase::Up, PointerType::Mouse, inside, false)?;

    let mut secure = Field::new("    input.secure-entry: true\n")?;
    let inside = secure.inside()?;
    secure.pointer(PointerPhase::Down, PointerType::Mouse, inside, false)?;
    let (_, moved) = secure.pointer(
        PointerPhase::Move,
        PointerType::Mouse,
        Point { x: inside.x + 30.0, ..inside },
        false,
    )?;
    assert!(
        !moved.requests.iter().any(|request| matches!(request, Request::DragOffer(_))),
        "password text never exports"
    );
    Ok(())
}

// Used by preparation's existing first test, after its original assertions.
// The real selected-input fixture and public Engine remain the sole owners.
pub(super) fn prepared_selected_text_begins_once(move_before_begin: bool) -> Result<(), String> {
    const FIELD: &str = "screens/app.dsn#app/field";
    let mut field = Field::for_shell(
        "    state.derived: { $dragging = self.manipulation.dragging }\n",
        Some(desen_frame::ShellKind::Web),
    )?;
    let inside = field.inside()?;
    let (down_id, down) = field.pointer(PointerPhase::Down, PointerType::Mouse, inside, false)?;
    assert_eq!(field.range()?, SELECTED);
    let prepares: Vec<_> =
        down.requests.iter().map(|q| format!("{q:?}")).filter(|q| q.starts_with("DragPrepare(")).collect();
    assert_eq!(prepares.len(), 1, "actual intrinsic selected-text press prepares once");
    assert!(prepares[0].contains("text: Some(\"beta\")"), "{}", prepares[0]);
    assert!(prepares[0].contains("effect: Copy"), "{}", prepares[0]);
    assert_eq!(field.engine.state(ROOT, "events"), Some(words(&[])));
    assert_eq!(field.engine.state(FIELD, "dragging"), Some(Value::Boolean(false)));
    let number = |name: &str| -> Result<u64, String> {
        prepares[0]
            .split_once(&format!("{name}: "))
            .and_then(|(_, tail)| tail.split(',').next())
            .and_then(|s| s.trim().parse().ok())
            .ok_or_else(|| format!("the issued preparation lacks {name}: {}", prepares[0]))
    };
    let request = number("id")?;
    let source_epoch = number("source_epoch")?;
    let at = Point { x: inside.x + 30.0, ..inside };
    if move_before_begin {
        let (_, moved) = field.pointer(PointerPhase::Move, PointerType::Mouse, at, false)?;
        assert_eq!(field.engine.state(ROOT, "events"), Some(words(&["start"])));
        assert!(
            !moved.requests.iter().any(|q| {
                let q = format!("{q:?}");
                q.starts_with("DragPrepare(") || q.starts_with("DragOffer(")
            }),
            "an actual Move cannot replace the issued request or frozen preview"
        );
    }
    let begin = desen_frame::DataReply {
        request,
        part: desen_frame::DataPart::Update {
            value: desen_frame::ReplyValue::Record(vec![
                ("kind".into(), desen_frame::ReplyValue::Text("native-drag-begin".into())),
                ("input".into(), desen_frame::ReplyValue::Text(down_id.to_string())),
                ("pointer".into(), desen_frame::ReplyValue::Text("1".into())),
                ("source-epoch".into(), desen_frame::ReplyValue::Text(source_epoch.to_string())),
                (
                    "position".into(),
                    desen_frame::ReplyValue::Record(vec![
                        ("x".into(), desen_frame::ReplyValue::Number(f64::from(at.x))),
                        ("y".into(), desen_frame::ReplyValue::Number(f64::from(at.y))),
                    ]),
                ),
            ]),
        },
    };
    for _ in 0..2 {
        field.now += 10.0;
        field.engine.send(Message { t: field.now, body: MessageBody::Data(begin.clone()) });
        let begun = field.tick()?;
        assert!(
            !begun.requests.iter().any(|q| {
                let q = format!("{q:?}");
                q.starts_with("DragPrepare(") || q.starts_with("DragOffer(")
            }),
            "strict begin consumes the SAME issued preparation"
        );
        assert_eq!(field.engine.state(ROOT, "events"), Some(words(&["start"])));
        assert_eq!(field.engine.state(FIELD, "dragging"), Some(Value::Boolean(true)));
        assert_eq!(field.range()?, SELECTED);
    }
    field.now += 10.0;
    field.engine.send(Message {
        t: field.now,
        body: MessageBody::Data(desen_frame::DataReply {
            request,
            part: desen_frame::DataPart::End { value: desen_frame::ReplyValue::Bool(true) },
        }),
    });
    field.tick()?;
    assert_eq!(field.engine.state(ROOT, "events"), Some(words(&["start", "end"])));
    assert_eq!(field.engine.state(FIELD, "dragging"), Some(Value::Boolean(false)));
    assert_eq!(field.engine.state(ROOT, "value"), Some(Value::Text(Rc::from("alpha beta gamma"))));
    Ok(())
}
