//! Touch text selection through the public engine stream (06 §5.8, I3).

use super::*;
use desen_frame::TextInputSession;

const ROOT: &str = "screens/app.dsn#app";

/// The field's authored handlers, which count its gestures.
const HANDLERS: &str = "    interaction.gesture.long-press: set $holds = $holds + 1
    interaction.gesture.tap: set $taps = $taps + 1
    interaction.pointer.click: set $clicks = $clicks + 1
";

struct Field {
    engine: Engine,
    now: f64,
    next: u64,
    session: Option<TextInputSession>,
    frame: Option<desen_frame::Frame>,
}

impl Field {
    fn new(value: &str, kind: &str, width: u32, rules: &str) -> Self {
        Self::with_text_size(value, kind, width, 18, rules)
    }

    fn with_text_size(value: &str, kind: &str, width: u32, text_size: u32, rules: &str) -> Self {
        Self::build(value, kind, width, text_size, HANDLERS, rules)
    }

    /// A field without authored handlers: its results are its built-ins'.
    fn bare(value: &str, kind: &str, width: u32, rules: &str) -> Self {
        Self::build(value, kind, width, 18, "", rules)
    }

    fn build(value: &str, kind: &str, width: u32, text_size: u32, handlers: &str, rules: &str) -> Self {
        let value = value.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        let source = format!(
            "thing app
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  structure.screen: true
  appearance.clipping: true
  state.local: {{ $value: text = \"{value}\", $holds = 0, $taps = 0, $clicks = 0, $covered = false }}
  interaction.keyboard.key(\"F1\"): set $covered = true
  interaction.keyboard.key(\"F3\"): set $covered = false

  thing field
    geometry.position.x: 20
    geometry.position.y: 20
    geometry.size.width: {width}
    geometry.size.height: 140
    layout.distribution.padding: 8
    content.text.font: mono
    content.text.size: {text_size}
    content.text.selection.color: #1265AB
    input.type: {kind}
    input.value: $value
{handlers}{rules}"
        );
        Self { engine: running_app(&source), now: 10.0, next: 1, session: None, frame: None }
    }

    fn tick_at(&mut self, t: f64) -> TickOutput {
        self.now = t;
        let out = tick(&mut self.engine, t);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        if let Some(frame) = &out.frame {
            self.frame = Some(frame.clone());
        }
        for request in &out.requests {
            if let Request::TextInput(session) = request {
                self.session = (session.phase != TextInputPhase::Close).then(|| session.clone());
            }
        }
        out
    }

    fn wait(&mut self, ms: f64) -> TickOutput {
        self.tick_at(self.now + ms)
    }

    fn environment(&mut self, density: f64, shell: desen_frame::ShellKind, os: desen_frame::Os) {
        self.now += 1.0;
        self.engine.send(Message {
            t: self.now,
            body: MessageBody::Environment(EnvironmentUpdate {
                density: Some(density),
                shell: Some(shell),
                os: Some(os),
                ..EnvironmentUpdate::default()
            }),
        });
        self.tick_at(self.now + 0.01);
    }

    fn finger(&mut self, kind: PointerPhase, contact: u64, point: Point) -> TickOutput {
        self.queue_finger_at(self.now + 10.0, kind, contact, point);
        self.tick_at(self.now + 0.01)
    }

    fn mouse(&mut self, kind: PointerPhase, point: Point) -> TickOutput {
        self.now += 10.0;
        self.engine.send(press(self.now, self.next, kind, point.x, point.y));
        self.next += 1;
        self.tick_at(self.now + 0.01)
    }

    /// The `select-all` input (09 §4.4 item 7), then its own tick.
    /// `token` names the edit menu it was chosen from, if any.
    fn select_all(&mut self, token: Option<u64>) -> TickOutput {
        self.now += 10.0;
        self.engine.send(select_all_message(self.now, self.next, token));
        self.next += 1;
        self.tick_at(self.now + 0.01)
    }

    /// F1 (which sets `$covered`) and a menu's Select All with `token`, in
    /// one batch.
    fn cover_and_select_all(&mut self, token: u64) -> TickOutput {
        self.now += 10.0;
        self.engine.send(key(self.now, self.next, "F1", false));
        self.engine.send(select_all_message(self.now + 1.0, self.next + 2, Some(token)));
        self.next += 4;
        self.tick_at(self.now + 2.0)
    }

    /// A stationary touch held for LONG_PRESS, then lifted; the tick that
    /// asked for its callout.
    fn long_press(&mut self, contact: u64, point: Point) -> TickOutput {
        self.finger(PointerPhase::Down, contact, point);
        let out = self.wait(500.0);
        self.finger(PointerPhase::Up, contact, point);
        out
    }

    fn queue_finger_at(&mut self, t: f64, kind: PointerPhase, contact: u64, point: Point) -> u64 {
        self.now = t;
        let id = self.next;
        let mut message = press(t, id, kind, point.x, point.y);
        self.next += 1;
        if let MessageBody::Input(Input { kind: InputKind::Pointer(pointer), .. }) = &mut message.body {
            pointer.pointer = contact;
            pointer.pointer_type = PointerType::Touch;
            pointer.pressure = 1.0;
            if kind == PointerPhase::Move {
                pointer.buttons = vec![desen_frame::PointerButton::Primary];
            }
        }
        self.engine.send(message);
        id
    }

    fn text(&mut self, event: TextEvent) {
        self.now += 10.0;
        self.engine.send(text_event(self.now, self.next, event));
        self.next += 1;
        self.tick_at(self.now + 0.01);
    }

    fn select(&mut self, start: u32, end: u32) -> TextInputSession {
        self.text(TextEvent::Select { range: TextRange { start, end } });
        self.session.clone().expect("the focused field has a session")
    }

    fn open(&mut self) {
        let point = Point { x: 30.0, y: 38.0 };
        self.finger(PointerPhase::Down, 7, point);
        self.finger(PointerPhase::Up, 7, point);
        assert!(self.session.is_some(), "a real tap opens the editing session");
    }

    fn range(&self) -> TextRange {
        self.session.as_ref().expect("an editing session").selection
    }

    fn count(&mut self, name: &str) -> Option<Value> {
        self.engine.state(ROOT, name)
    }
}

// A range's start circle sits above its caret; the end circle sits below.
// A collapsed caret has no circle; its vertical caret remains draggable.
fn handle(session: &TextInputSession) -> Point {
    selection_handle(session, true)
}

fn selection_handle(session: &TextInputSession, end: bool) -> Point {
    let caret = session.caret;
    Point {
        x: caret.x + caret.width / 2.0,
        y: if end { caret.y + caret.height + 6.0 } else { caret.y - 6.0 },
    }
}

fn caret_center(session: &TextInputSession) -> Point {
    let caret = session.caret;
    Point { x: caret.x + caret.width / 2.0, y: caret.y + caret.height / 2.0 }
}

fn painted_selection_circles(field: &Field) -> Vec<desen_frame::RectPart> {
    let mut painted = Vec::new();
    parts(&field.frame.as_ref().expect("the painted frame").root, &mut painted);
    painted
        .into_iter()
        .filter_map(|part| match part {
            PartKind::Rect(rect)
                if rect.fill == Some(FramePaint::Solid(Rgba8::new(0x12, 0x65, 0xAB, 255)))
                    && rect.radii.iter().all(|radius| radius.x > 0.0 && radius.y > 0.0) =>
            {
                Some(rect)
            }
            _ => None,
        })
        .collect()
}

fn translated(from: Point, origin: &TextInputSession, target: &TextInputSession) -> Point {
    Point { x: from.x + target.caret.x - origin.caret.x, y: from.y + target.caret.y - origin.caret.y }
}

fn painted_rects_with_color(field: &Field, color: Rgba8) -> Vec<desen_frame::RectPart> {
    let mut painted = Vec::new();
    parts(&field.frame.as_ref().expect("the painted frame").root, &mut painted);
    painted
        .into_iter()
        .filter_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => Some(rect),
            _ => None,
        })
        .collect()
}

fn assert_range_paints_without_a_caret(field: &Field, caret_color: Rgba8) {
    assert_ne!(field.range().start, field.range().end);
    assert!(
        painted_rects_with_color(field, caret_color).is_empty(),
        "a selected range paints no caret, including at the held endpoint"
    );
    assert_eq!(painted_selection_circles(field).len(), 2, "both selection circles remain painted");
    assert!(
        painted_rects_with_color(field, Rgba8::new(0x12, 0x65, 0xAB, 255))
            .iter()
            .any(|rect| rect.radii.iter().all(|radius| radius.x == 0.0 && radius.y == 0.0)),
        "the selected text remains highlighted"
    );
    let caret = field.session.as_ref().unwrap().caret;
    assert!(caret.width > 0.0 && caret.height > 0.0, "the session retains real endpoint geometry");
}

fn viewport_rects_with_color(
    field: &Field,
    color: Rgba8,
    density: f64,
) -> Vec<(desen_frame::RectPart, crate::layout::Rect)> {
    use crate::layout::{Matrix, Rect};
    fn collect(layer: &Layer, parent: Matrix, color: Rgba8, out: &mut Vec<(desen_frame::RectPart, Rect)>) {
        let matrix = parent.then_apply(&Matrix(layer.transform.map(f64::from)));
        for part in &layer.parts {
            match &part.kind {
                PartKind::Layer(child) => collect(child, matrix, color, out),
                PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => {
                    let b = rect.bounds;
                    let local = Rect::new(b.x.into(), b.y.into(), b.width.into(), b.height.into());
                    out.push((rect.clone(), matrix.apply_rect(&local).expect("finite authored geometry")));
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    collect(
        &field.frame.as_ref().unwrap().root,
        Matrix::scale(1.0 / density, 1.0 / density),
        color,
        &mut out,
    );
    out
}

fn assert_same_painted_rect(actual: crate::layout::Rect, expected: crate::layout::Rect) {
    for (a, b) in [
        (actual.x, expected.x),
        (actual.y, expected.y),
        (actual.width, expected.width),
        (actual.height, expected.height),
    ] {
        assert!((a - b).abs() < 0.0001, "same rendered caret geometry: {actual:?} != {expected:?}");
    }
}

#[test]
fn selection_endpoints_paint_opposite_circles_and_caret_sized_bars_through_collapse_and_crossing() {
    use crate::interaction::pointer::ClaimKind::TextSelection;
    let blue = Rgba8::new(0x12, 0x65, 0xAB, 255);
    let normal = Rgba8::new(0xD1, 0x2C, 0x78, 255);
    for (density, shell, os) in [
        (1.0, desen_frame::ShellKind::Web, desen_frame::Os::Ios),
        (3.0, desen_frame::ShellKind::Web, desen_frame::Os::Android),
        (2.0, desen_frame::ShellKind::Native, desen_frame::Os::Macos),
    ] {
        let mut field = Field::new(
            "alpha beta gamma",
            "line",
            320,
            "    input.caret.width: 3\n    input.caret.color: #D12C78\n",
        );
        field.environment(density, shell, os);
        field.open();
        let mut positions = Vec::new();
        let mut carets = Vec::new();
        for offset in 0..=16 {
            positions.push(field.select(offset, offset));
            let painted = viewport_rects_with_color(&field, normal, density);
            assert_eq!(painted.len(), 1, "ordinary collapsed caret remains authored");
            assert_eq!(painted[0].1.width, 3.0, "the authored caret width is actually exercised");
            carets.push(painted[0].1);
        }
        field.select(5, 10);
        assert_endpoint_geometry(&field, density, 5, 10, &carets, blue, normal);
        for (contact, end, origin, steps) in [
            (8, false, 5, vec![(10, 10, 10), (13, 10, 13), (7, 7, 10)]),
            (9, true, 10, vec![(7, 7, 7), (2, 2, 7), (12, 7, 12)]),
        ] {
            let from = selection_handle(&positions[origin], end);
            field.finger(PointerPhase::Down, contact, from);
            assert_eq!(field.engine.input.claim(), Some(TextSelection));
            for (target, start, finish) in &steps {
                let to = translated(from, &positions[origin], &positions[*target]);
                field.finger(PointerPhase::Move, contact, to);
                assert_eq!(field.range(), TextRange { start: *start as u32, end: *finish as u32 });
                assert!(painted_rects_with_color(&field, normal).is_empty());
                if start == finish {
                    assert!(painted_selection_circles(&field).is_empty(), "collapsed drag has no circles");
                    let bars = viewport_rects_with_color(&field, blue, density);
                    assert_eq!(bars.len(), 1, "only one opaque blue caret is painted during collapse");
                    assert_same_painted_rect(bars[0].1, carets[*target]);
                    // The ordinary caret's first 500 ms on-phase has
                    // elapsed; the held selection caret stays steady.
                    field.wait(501.0);
                    assert_eq!(field.engine.input.claim(), Some(TextSelection));
                    assert!(painted_rects_with_color(&field, normal).is_empty());
                    assert!(painted_selection_circles(&field).is_empty());
                    let held = viewport_rects_with_color(&field, blue, density);
                    assert_eq!(held.len(), 1, "the held blue caret never follows the normal blink off-phase");
                    assert_same_painted_rect(held[0].1, carets[*target]);
                } else {
                    assert_endpoint_geometry(&field, density, *start, *finish, &carets, blue, normal);
                }
            }
            let last = steps.last().unwrap();
            let to = translated(from, &positions[origin], &positions[last.0]);
            field.finger(PointerPhase::Up, contact, to);
            assert_endpoint_geometry(&field, density, last.1, last.2, &carets, blue, normal);
        }
        // Regrab an endpoint, release it exactly on its opposite end, and
        // recover the ordinary caret without leaving a blue drag indicator.
        let from = handle(&positions[12]);
        let to = translated(from, &positions[12], &positions[7]);
        field.finger(PointerPhase::Down, 10, from);
        field.finger(PointerPhase::Move, 10, to);
        assert_eq!(field.range(), TextRange { start: 7, end: 7 });
        assert_eq!(viewport_rects_with_color(&field, blue, density).len(), 1);
        field.finger(PointerPhase::Up, 10, to);
        assert!(viewport_rects_with_color(&field, blue, density).is_empty());
        assert!(painted_selection_circles(&field).is_empty());
        let painted = viewport_rects_with_color(&field, normal, density);
        assert_eq!(painted.len(), 1);
        assert_same_painted_rect(painted[0].1, carets[7]);

        field.select(5, 10);
        let from = handle(&positions[10]);
        let to = translated(from, &positions[10], &positions[5]);
        field.finger(PointerPhase::Down, 12, from);
        field.finger(PointerPhase::Move, 12, to);
        assert_eq!(field.range(), TextRange { start: 5, end: 5 });
        assert_eq!(viewport_rects_with_color(&field, blue, density).len(), 1);
        field.finger(PointerPhase::Cancel, 12, to);
        assert_eq!(field.engine.input.claim(), None);
        assert_eq!(field.range(), TextRange { start: 5, end: 5 });
        assert!(viewport_rects_with_color(&field, blue, density).is_empty());
        assert!(painted_selection_circles(&field).is_empty());
        field.select(5, 5); // Refresh the ordinary caret's blink phase without editing the value.
        let cancelled = viewport_rects_with_color(&field, normal, density);
        assert_eq!(cancelled.len(), 1, "cancel restores the ordinary authored caret");
        assert_same_painted_rect(cancelled[0].1, carets[5]);
        field.select(7, 7);
        field.finger(PointerPhase::Down, 11, caret_center(&positions[7]));
        field.finger(PointerPhase::Move, 11, caret_center(&positions[10]));
        assert_eq!(field.range(), TextRange { start: 10, end: 10 }, "direct caret dragging is retained");
        field.finger(PointerPhase::Up, 11, caret_center(&positions[10]));
        assert!(painted_selection_circles(&field).is_empty());
        assert_eq!(field.count("value"), Some(text("alpha beta gamma")));
    }
}

fn assert_endpoint_geometry(
    field: &Field,
    density: f64,
    start: usize,
    end: usize,
    carets: &[crate::layout::Rect],
    blue: Rgba8,
    normal: Rgba8,
) {
    assert!(painted_rects_with_color(field, normal).is_empty());
    let painted = viewport_rects_with_color(field, blue, density);
    let mut circles: Vec<_> = painted.iter().filter(|(r, _)| r.radii.iter().all(|p| p.x > 0.0)).collect();
    let bars: Vec<_> = painted
        .iter()
        .filter(|(r, b)| r.radii.iter().all(|p| p.x == 0.0) && (b.width - 3.0).abs() < 0.0001)
        .collect();
    assert_eq!(circles.len(), 2);
    assert_eq!(bars.len(), 2, "each noncollapsed endpoint paints its own caret-sized blue bar");
    for expected in [carets[start], carets[end]] {
        let actual = bars
            .iter()
            .min_by(|(_, a), (_, b)| (a.x - expected.x).abs().total_cmp(&(b.x - expected.x).abs()))
            .unwrap();
        assert_same_painted_rect(actual.1, expected);
    }
    circles.sort_by(|(_, a), (_, b)| a.y.total_cmp(&b.y));
    for (circle, expected) in [(circles[0], carets[start]), (circles[1], carets[end])] {
        assert_eq!((circle.1.width, circle.1.height), (12.0, 12.0));
        assert!((circle.1.x + 6.0 - expected.x - expected.width / 2.0).abs() <= 0.5 / density + 0.0001);
    }
    assert!((circles[0].1.y + 12.0 - carets[start].y).abs() < 0.0001, "start circle sits above its caret");
    assert!(
        (circles[1].1.y - carets[end].y - carets[end].height).abs() < 0.0001,
        "end circle sits below its caret"
    );
}

#[test]
fn selected_ranges_keep_their_highlight_and_handles_without_painting_an_endpoint_caret() {
    use crate::interaction::pointer::ClaimKind::TextSelection;
    for (density, shell, os, color, caret_color) in [
        (
            1.0,
            desen_frame::ShellKind::Web,
            desen_frame::Os::Ios,
            "#D12C78",
            Rgba8::new(0xD1, 0x2C, 0x78, 255),
        ),
        (
            3.0,
            desen_frame::ShellKind::Web,
            desen_frame::Os::Ios,
            "#13A5B6",
            Rgba8::new(0x13, 0xA5, 0xB6, 255),
        ),
        (
            2.0,
            desen_frame::ShellKind::Native,
            desen_frame::Os::Macos,
            "#D12C78",
            Rgba8::new(0xD1, 0x2C, 0x78, 255),
        ),
    ] {
        let rules = format!("    input.caret.color: {color}\n    input.caret.width: 3\n");
        let mut field = Field::new("alpha beta gamma", "line", 320, &rules);
        field.environment(density, shell, os);
        field.open();
        let at2 = field.select(2, 2);
        let at5 = field.select(5, 5);
        let at7 = field.select(7, 7);
        let at10 = field.select(10, 10);
        let at13 = field.select(13, 13);
        let at15 = field.select(15, 15);
        assert_eq!(painted_rects_with_color(&field, caret_color).len(), 1, "the collapsed caret is lit");
        assert!(painted_selection_circles(&field).is_empty());

        field.select(5, 10);
        assert_range_paints_without_a_caret(&field, caret_color);
        // Extend the end, shrink the start, then regrab each endpoint and
        // cross its fixed opposite endpoint. Only the range presentation changes.
        for (contact, origin, target, expected) in [
            (8, &at10, &at13, TextRange { start: 5, end: 13 }),
            (9, &at5, &at7, TextRange { start: 7, end: 13 }),
            (10, &at7, &at15, TextRange { start: 13, end: 15 }),
            (11, &at15, &at2, TextRange { start: 2, end: 13 }),
        ] {
            let from = selection_handle(origin, origin.selection.end == field.range().end);
            let to = translated(from, origin, target);
            field.finger(PointerPhase::Down, contact, from);
            assert_eq!(field.engine.input.claim(), Some(TextSelection));
            assert_range_paints_without_a_caret(&field, caret_color);
            field.finger(PointerPhase::Move, contact, to);
            assert_eq!(field.range(), expected);
            assert_range_paints_without_a_caret(&field, caret_color);
            field.finger(PointerPhase::Up, contact, to);
            assert_eq!(field.range(), expected);
            assert_range_paints_without_a_caret(&field, caret_color);
        }
        field.select(7, 7);
        assert_eq!(
            painted_rects_with_color(&field, caret_color).len(),
            1,
            "collapsing restores the lit caret"
        );
        assert!(painted_selection_circles(&field).is_empty());

        // A preedit replaces the model's range but has an empty display
        // selection of its own, so its actual IME caret must stay visible.
        field.select(5, 10);
        field.text(TextEvent::Compose { text: "🙂".into(), cursor: 1 });
        let composing = field.session.as_ref().unwrap();
        assert!(composing.preedit.is_some());
        assert_eq!(composing.selection.start, composing.selection.end);
        assert_eq!(painted_rects_with_color(&field, caret_color).len(), 1, "preedit keeps its own caret");
        assert!(painted_selection_circles(&field).is_empty());
        field.text(TextEvent::ComposeCancel);
        assert_range_paints_without_a_caret(&field, caret_color);
        field.select(7, 7);
        assert_eq!(painted_rects_with_color(&field, caret_color).len(), 1);
        assert_eq!(field.count("value"), Some(text("alpha beta gamma")), "painting never edits the value");
    }
}

#[test]
fn a_stationary_touch_selects_a_word_and_does_not_tap_after_its_long_press() {
    let mut field = Field::new("alpha beta gamma", "line", 320, "");
    let point = Point { x: 30.0, y: 38.0 };
    field.finger(PointerPhase::Down, 7, point);
    field.wait(499.0);
    assert_eq!(field.count("holds"), Some(n(0.0)));
    // LONG_PRESS is 500 ms in spec 07 §17, including on the base commit.
    field.wait(1.0);
    assert_eq!(field.count("holds"), Some(n(1.0)), "the core timer dispatches the held contact");
    assert_eq!(field.range(), TextRange { start: 0, end: 5 });
    field.finger(PointerPhase::Up, 7, point);
    assert_eq!(field.range(), TextRange { start: 0, end: 5 }, "release keeps the selected word");
    assert_eq!(field.count("taps"), Some(n(0.0)));
    assert_eq!(field.count("clicks"), Some(n(0.0)));
    field.wait(600.0);
    assert_eq!(field.count("holds"), Some(n(1.0)), "the timer fires once");
}

#[test]
fn preventing_press_defaults_preserves_the_authored_long_press_event() {
    let mut field = Field::new("alpha beta", "line", 320, "    interaction.pointer.press: prevent\n");
    let point = Point { x: 30.0, y: 38.0 };
    field.finger(PointerPhase::Down, 7, point);
    field.wait(500.0);
    assert_eq!(field.count("holds"), Some(n(1.0)), "prevent cancels defaults, not the handler");
    assert!(field.session.is_none(), "the prevented built-in does not focus or select text");
    field.finger(PointerPhase::Up, 7, point);
    assert_eq!(field.count("taps"), Some(n(0.0)));
    assert_eq!(field.count("clicks"), Some(n(0.0)));
}

/// A point on the painted range `start..end`, halfway between its two
/// carets on their line; the range is selected afterwards.
fn on_range(field: &mut Field, start: u32, end: u32) -> Point {
    let from = field.select(start, start).caret;
    let to = field.select(end, end).caret;
    field.select(start, end);
    Point { x: (from.x + to.x) / 2.0, y: from.y + from.height / 2.0 }
}

/// The edit menu a tick asks for: its kind and commands.
fn menu_of(out: &TickOutput) -> Option<(desen_frame::EditMenuKind, Vec<desen_frame::EditCommand>)> {
    menus_of(out).into_iter().next()
}

/// Every edit menu a tick asks for, in order.
fn menus_of(out: &TickOutput) -> Vec<(desen_frame::EditMenuKind, Vec<desen_frame::EditCommand>)> {
    out.requests
        .iter()
        .filter_map(|r| match r {
            Request::EditMenu { kind, commands, .. } => Some((*kind, commands.clone())),
            _ => None,
        })
        .collect()
}

/// A held touch's callout belongs to the input it was held on: when that
/// input moves away from under the touch before LONG_PRESS, the long press
/// still selects its word and asks for its callout (06 §5.8 item 3.2,
/// §5.2, §5.9). A secondary press's context is hit-tested again where it
/// lands (06 §5.1 item 5).
#[test]
fn a_held_touchs_callout_stays_with_its_input_when_the_input_moves_away() {
    use desen_frame::EditCommand::{Copy, Cut, Paste, SelectAll};
    use desen_frame::EditMenuKind::Callout;
    let edit_menus = |out: &TickOutput| -> Vec<(desen_frame::EditMenuKind, Vec<desen_frame::EditCommand>)> {
        out.requests
            .iter()
            .filter_map(|r| match r {
                Request::EditMenu { kind, commands, .. } => Some((*kind, commands.clone())),
                _ => None,
            })
            .collect()
    };
    // F1 moves the input 150 px to the right, away from the held touch.
    let mut field = Field::new(
        "alpha beta gamma",
        "line",
        320,
        "    geometry.transform.translate.x: $covered ? 150 : 0\n",
    );
    field.open();
    let held = Point { x: 30.0, y: 38.0 };
    let input = field.engine.find("screens/app.dsn#app/field").expect("the field");
    // The input's left edge in viewport px, and whether the held point lies
    // in its border box (transformed, 01 G12).
    let under = |field: &Field| {
        let r = field.engine.bounds(input).expect("the field's bounds");
        let (x, y) = (f64::from(held.x), f64::from(held.y));
        (r.x, r.x <= x && x < r.x + r.width && r.y <= y && y < r.y + r.height)
    };
    assert_eq!(under(&field), (20.0, true), "the held point is on the input before it moves");
    field.finger(PointerPhase::Down, 9, held);
    field.now += 10.0;
    field.engine.send(key(field.now, field.next, "F1", false));
    field.next += 1;
    field.tick_at(field.now + 0.01);
    assert_eq!(field.count("covered"), Some(Value::Boolean(true)), "F1 set $covered");
    assert_eq!(under(&field), (170.0, false), "the input moved 150 px, away from the held point");
    assert_eq!(field.count("holds"), Some(n(0.0)), "no long press before LONG_PRESS");
    let out = field.wait(500.0);
    assert_eq!(field.count("holds"), Some(n(1.0)), "the held touch's long press reached its input once");
    let range = field.range();
    assert!(range.start < range.end, "the long press selects the word it was held on: {range:?}");
    assert_eq!(
        edit_menus(&out),
        vec![(Callout, vec![Cut, Copy, Paste, SelectAll])],
        "the held touch's own input asks for its callout"
    );
    field.finger(PointerPhase::Up, 9, held);

    // A secondary press at the old point now hits no input: its context,
    // hit-tested again, asks for no edit menu.
    let mut menus = Vec::new();
    for kind in [PointerPhase::Down, PointerPhase::Up] {
        field.now += 10.0;
        let mut message = press(field.now, field.next, kind, held.x, held.y);
        field.next += 1;
        if let MessageBody::Input(Input { kind: InputKind::Pointer(pointer), .. }) = &mut message.body {
            pointer.button = Some(desen_frame::PointerButton::Secondary);
            pointer.buttons = if kind == PointerPhase::Down {
                vec![desen_frame::PointerButton::Secondary]
            } else {
                Vec::new()
            };
        }
        field.engine.send(message);
        let out = field.tick_at(field.now + 0.01);
        menus.extend(edit_menus(&out));
    }
    assert_eq!(menus, vec![], "a secondary press's context is hit-tested where it lands");
}

#[test]
fn a_tap_on_the_selected_text_keeps_the_range_and_asks_for_the_callout() {
    use desen_frame::EditCommand::{Copy, Cut, Paste, SelectAll};
    // A readonly input's tap is no text activation (09 §6.1); the others are.
    let cases = [
        ("", vec![Cut, Copy, Paste, SelectAll], true),
        ("    input.readonly: true\n", vec![Copy, SelectAll], false),
        ("    input.secure-entry: true\n", vec![Paste, SelectAll], true),
    ];
    for (rules, commands, activates) in cases {
        let mut field = Field::new("alpha beta gamma", "line", 320, rules);
        field.open();
        let inside = on_range(&mut field, 6, 10);
        field.wait(1000.0);
        let up = field.next + 1;
        field.finger(PointerPhase::Down, 8, inside);
        let out = field.finger(PointerPhase::Up, 8, inside);
        assert_eq!(field.range(), TextRange { start: 6, end: 10 }, "{rules:?}: the tap keeps the range");
        assert_eq!(
            menu_of(&out),
            Some((desen_frame::EditMenuKind::Callout, commands)),
            "{rules:?}: {:?}",
            out.requests
        );
        assert_eq!(field.count("taps"), Some(n(2.0)), "{rules:?}: the authored tap still runs");
        let kept = out.inputs.iter().find(|r| r.id == up).map(|r| r.text_input);
        // An ordinary tap outside the range activates the same way.
        field.wait(1000.0);
        let up = field.next + 1;
        let outside = Point { x: 30.0, y: inside.y };
        field.finger(PointerPhase::Down, 9, outside);
        let out = field.finger(PointerPhase::Up, 9, outside);
        let ordinary = out.inputs.iter().find(|r| r.id == up).map(|r| r.text_input);
        assert_eq!(kept, Some(activates), "{rules:?}: the tap on the range is a real text activation");
        assert_eq!(kept, ordinary, "{rules:?}: like an ordinary tap");
    }

    // A designed `context` that prevents keeps the range and shows no menu.
    let mut field = Field::new("alpha beta gamma", "line", 320, "    interaction.pointer.context: prevent\n");
    field.open();
    let inside = on_range(&mut field, 6, 10);
    field.wait(1000.0);
    field.finger(PointerPhase::Down, 8, inside);
    let out = field.finger(PointerPhase::Up, 8, inside);
    assert_eq!(field.range(), TextRange { start: 6, end: 10 });
    assert_eq!(menu_of(&out), None, "{:?}", out.requests);

    // Outside the range a tap moves the caret. On a whole range, one tap
    // keeps it; the second selects the word and the third the value.
    let mut field = Field::new("alpha beta gamma", "line", 320, "");
    field.open();
    let inside = on_range(&mut field, 6, 10);
    field.wait(1000.0);
    let outside = Point { x: 30.0, y: inside.y };
    field.finger(PointerPhase::Down, 8, outside);
    let out = field.finger(PointerPhase::Up, 8, outside);
    let caret = field.range();
    assert!(caret.start == caret.end && caret.end < 6, "a tap outside the range moves the caret: {caret:?}");
    assert_eq!(menu_of(&out), None, "{:?}", out.requests);
    field.select(0, 16);
    field.wait(1000.0);
    for (contact, start, end) in [(9, 0, 16), (10, 6, 10), (11, 0, 16)] {
        field.finger(PointerPhase::Down, contact, inside);
        field.finger(PointerPhase::Up, contact, inside);
        assert_eq!(field.range(), TextRange { start, end }, "tap of contact {contact}");
    }
}

#[test]
fn a_long_press_on_the_selected_text_keeps_the_range_and_asks_for_the_callout() {
    use desen_frame::EditCommand::{Copy, Cut, Paste, SelectAll};
    let callout = Some((desen_frame::EditMenuKind::Callout, vec![Cut, Copy, Paste, SelectAll]));
    let mut field = Field::new("alpha beta gamma", "line", 320, "");
    field.open();
    let inside = on_range(&mut field, 6, 10);
    field.select(0, 16);
    field.wait(1000.0);
    field.finger(PointerPhase::Down, 8, inside);
    let out = field.wait(500.0);
    assert_eq!(field.count("holds"), Some(n(1.0)));
    assert_eq!(field.range(), TextRange { start: 0, end: 16 }, "the long press keeps the range");
    assert_eq!(menu_of(&out), callout, "{:?}", out.requests);
    field.finger(PointerPhase::Up, 8, inside);
    assert_eq!(field.range(), TextRange { start: 0, end: 16 });
    assert_eq!(field.count("taps"), Some(n(1.0)), "no tap after the long press");

    // Outside the range a long press still selects the word under it.
    field.select(6, 10);
    field.wait(1000.0);
    let outside = Point { x: 30.0, y: inside.y };
    field.finger(PointerPhase::Down, 9, outside);
    let out = field.wait(500.0);
    assert_eq!(field.count("holds"), Some(n(2.0)));
    assert_eq!(field.range(), TextRange { start: 0, end: 5 });
    assert_eq!(menu_of(&out), callout, "{:?}", out.requests);
    field.finger(PointerPhase::Up, 9, outside);
}

#[test]
fn a_touch_on_a_range_made_without_touch_shows_its_handles_and_keeps_it() {
    // No authored handler runs: the result is the built-in's (06 §9.5).
    for (rules, activates) in [("", true), ("    input.readonly: true\n", false)] {
        let mut field = Field::bare("alpha beta gamma", "line", 320, rules);
        let point = Point { x: 30.0, y: 38.0 };
        field.mouse(PointerPhase::Down, point);
        field.mouse(PointerPhase::Up, point);
        let inside = on_range(&mut field, 6, 10);
        assert!(
            painted_selection_circles(&field).is_empty(),
            "{rules:?}: a mouse range has no touch handles"
        );
        field.wait(1000.0);
        let up = field.next + 1;
        field.finger(PointerPhase::Down, 8, inside);
        let out = field.finger(PointerPhase::Up, 8, inside);
        assert_eq!(field.range(), TextRange { start: 6, end: 10 }, "{rules:?}: the touch keeps the range");
        assert_eq!(painted_selection_circles(&field).len(), 2, "{rules:?}: the touch shows the two handles");
        let result = out.inputs.iter().find(|r| r.id == up).map(|r| (r.consumed, r.text_input));
        assert_eq!(result, Some((true, activates)), "{rules:?}: {:?}", out.inputs);
    }
}

#[test]
fn a_callouts_menu_select_all_selects_the_value_and_shows_the_callout_again() {
    use desen_frame::EditCommand::{Copy, Cut, Paste, SelectAll};
    use desen_frame::EditMenuKind::Callout;
    let callout = vec![(Callout, vec![Cut, Copy, Paste, SelectAll])];
    // With no menu shown, Select All (the platform's Edit menu or a chord)
    // asks for none.
    let mut field = Field::new("alpha beta gamma", "line", 320, "");
    field.open();
    let out = field.select_all(None);
    assert_eq!(field.range(), TextRange { start: 0, end: 16 });
    assert_eq!(menus_of(&out), vec![], "{:?}", out.requests);

    // The long press's callout, then its Select All.
    let mut field = Field::new("alpha beta gamma", "line", 320, "");
    let point = Point { x: 30.0, y: 38.0 };
    field.finger(PointerPhase::Down, 7, point);
    let out = field.wait(500.0);
    assert_eq!(field.range(), TextRange { start: 0, end: 5 });
    assert_eq!(menus_of(&out), callout, "{:?}", out.requests);
    let token = token_of(&out).expect("the callout's token");
    let out = field.finger(PointerPhase::Up, 7, point);
    assert_eq!(menus_of(&out), vec![], "{:?}", out.requests);
    let out = field.select_all(Some(token));
    assert_eq!(field.range(), TextRange { start: 0, end: 16 });
    assert_eq!(menus_of(&out), callout, "the callout shows again for the new range: {:?}", out.requests);
    assert_ne!(token_of(&out), Some(token), "with a new token");
}

#[test]
fn a_callouts_menu_select_all_on_a_whole_value_still_shows_the_callout_again() {
    use desen_frame::EditCommand::{Copy, Cut, Paste, SelectAll};
    use desen_frame::EditMenuKind::Callout;
    let callout = vec![(Callout, vec![Cut, Copy, Paste, SelectAll])];
    let mut field = Field::new("alpha", "line", 320, "");
    let point = Point { x: 30.0, y: 38.0 };
    field.finger(PointerPhase::Down, 7, point);
    let out = field.wait(500.0);
    assert_eq!(field.range(), TextRange { start: 0, end: 5 }, "the word is the whole value");
    assert_eq!(menus_of(&out), callout, "{:?}", out.requests);
    let token = token_of(&out).expect("the callout's token");
    field.finger(PointerPhase::Up, 7, point);
    let out = field.select_all(Some(token));
    assert_eq!(field.range(), TextRange { start: 0, end: 5 }, "Select All changes no range here");
    assert_eq!(
        menus_of(&out),
        callout,
        "the chosen command still shows the callout again: {:?}",
        out.requests
    );
    assert_ne!(token_of(&out), Some(token), "with a new token");
}

/// Typing over the selected word a callout stands for replaces it and
/// closes the callout once, so its token selects nothing more; a copy,
/// which changes no value, keeps it (09 §5.10 item 4).
#[test]
fn typing_over_a_callouts_selection_closes_it_and_ends_its_token() {
    let closes = |out: &TickOutput| out.requests.iter().filter(|r| **r == Request::EditMenuClose).count();
    let mut field = Field::new("alpha beta gamma", "line", 320, "");
    let token = token_of(&field.long_press(7, Point { x: 30.0, y: 38.0 })).expect("the callout's token");
    assert_eq!(field.range(), TextRange { start: 0, end: 5 }, "the long press selected its word");

    field.now += 10.0;
    let copy = desen_frame::ClipboardInput {
        command: desen_frame::ClipboardCommand::Copy,
        text: None,
        files: Vec::new(),
    };
    field.engine.send(Message {
        t: field.now,
        body: MessageBody::Input(Input { id: field.next, kind: InputKind::Clipboard(copy) }),
    });
    field.next += 1;
    let out = field.tick_at(field.now + 0.01);
    assert!(out.requests.contains(&Request::ClipboardWrite { text: "alpha".into() }), "{:?}", out.requests);
    assert_eq!((closes(&out), menus_of(&out)), (0, vec![]), "a copy keeps the callout: {:?}", out.requests);

    field.now += 10.0;
    field.engine.send(text_event(field.now, field.next, TextEvent::Insert { text: "X".into() }));
    field.next += 1;
    let out = field.tick_at(field.now + 0.01);
    assert_eq!(field.count("value"), Some(text("X beta gamma")), "the typed text replaced the word");
    assert_eq!(field.range(), TextRange { start: 1, end: 1 });
    assert_eq!(
        (closes(&out), menus_of(&out)),
        (1, vec![]),
        "typing closes the callout once: {:?}",
        out.requests
    );

    let out = field.select_all(Some(token));
    assert_eq!(
        field.range(),
        TextRange { start: 1, end: 1 },
        "the closed callout's Select All selects nothing"
    );
    assert_eq!((closes(&out), menus_of(&out)), (0, vec![]), "{:?}", out.requests);
}

/// The token of the edit menu a tick asks for.
fn token_of(out: &TickOutput) -> Option<u64> {
    out.requests.iter().find_map(|r| match r {
        Request::EditMenu { token, .. } => Some(*token),
        _ => None,
    })
}

/// The `select-all` input with the token of the menu it came from.
fn select_all_message(t: f64, id: u64, token: Option<u64>) -> Message {
    Message { t, body: MessageBody::Input(Input { id, kind: InputKind::SelectAll { token } }) }
}

/// The text session a tick sent last.
fn last_session(out: &TickOutput) -> Option<TextInputSession> {
    out.requests.iter().rev().find_map(|r| match r {
        Request::TextInput(session) => Some(session.clone()),
        _ => None,
    })
}

/// Two line inputs: `a` holds "alpha beta" above `b`, which holds "gamma".
/// `kind` and `rules` are `a`'s; F1 sets `$locked`.
fn two_inputs(kind: &str, rules: &str) -> Engine {
    running_app(&format!(
        "thing app
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  structure.screen: true
  state.local: {{ $a: text = \"alpha beta\", $b: text = \"gamma\", $locked = false, $brange: desen::TextRange = {{ start: 0, end: 0 }}, $arange: desen::TextRange = {{ start: 0, end: 0 }} }}
  interaction.keyboard.key(\"F1\"): set $locked = true

  thing a
    geometry.position.x: 20
    geometry.position.y: 20
    geometry.size.width: 300
    geometry.size.height: 40
    content.text.font: mono
    input.type: {kind}
    input.value: $a
    input.selection: $arange
{rules}
  thing b
    geometry.position.x: 20
    geometry.position.y: 100
    geometry.size.width: 300
    geometry.size.height: 40
    content.text.font: mono
    input.type: line
    input.value: $b
    input.selection: $brange
"
    ))
}

/// A secondary mouse press and release at `point`, then a tick.
fn secondary_click(engine: &mut Engine, t: f64, id: u64, point: Point) -> TickOutput {
    for (phase, at) in [(PointerPhase::Down, t), (PointerPhase::Up, t + 0.1)] {
        let mut message = press(at, id + u64::from(phase == PointerPhase::Up), phase, point.x, point.y);
        if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut message.body {
            p.button = Some(desen_frame::PointerButton::Secondary);
            p.buttons = if phase == PointerPhase::Down {
                vec![desen_frame::PointerButton::Secondary]
            } else {
                Vec::new()
            };
        }
        engine.send(message);
    }
    tick(engine, t + 0.5)
}

#[test]
fn a_menu_select_all_runs_once_and_only_for_the_shown_menus_token() {
    use desen_frame::EditCommand::{Copy, Cut, Paste, SelectAll};
    use desen_frame::EditMenuKind::Callout;
    let callout = vec![(Callout, vec![Cut, Copy, Paste, SelectAll])];
    let point = Point { x: 30.0, y: 38.0 };
    let mut field = Field::new("alpha beta gamma", "line", 320, "");
    let first = token_of(&field.long_press(7, point)).expect("the callout's token");
    // Without a token (the platform's Edit menu or a chord) it selects,
    // shows no menu and leaves the shown menu's token.
    let out = field.select_all(None);
    assert_eq!(field.range(), TextRange { start: 0, end: 16 });
    assert_eq!(menus_of(&out), vec![], "{:?}", out.requests);
    field.select(6, 10);
    let out = field.select_all(Some(first));
    assert_eq!(field.range(), TextRange { start: 0, end: 16 });
    assert_eq!(menus_of(&out), callout, "{:?}", out.requests);
    let second = token_of(&out).expect("a fresh token");
    assert_ne!(second, first);
    // A used, replayed or unknown token selects nothing and leaves the live one.
    field.select(6, 10);
    for stale in [first, first, 0, second + 1] {
        let out = field.select_all(Some(stale));
        assert_eq!(field.range(), TextRange { start: 6, end: 10 }, "token {stale}");
        assert_eq!(menus_of(&out), vec![], "token {stale}: {:?}", out.requests);
    }
    let out = field.select_all(Some(second));
    assert_eq!(field.range(), TextRange { start: 0, end: 16 }, "the live token still runs");
    assert_eq!(menus_of(&out), callout, "{:?}", out.requests);
    // A newer request ends the older token.
    let third = token_of(&out).expect("a fresh token");
    field.select(6, 10);
    field.wait(1000.0);
    let fourth = token_of(&field.long_press(8, point)).expect("a newer callout");
    assert_ne!(fourth, third);
    field.select(6, 10);
    let out = field.select_all(Some(third));
    assert_eq!(field.range(), TextRange { start: 6, end: 10 });
    assert_eq!(menus_of(&out), vec![], "{:?}", out.requests);
    let out = field.select_all(Some(fourth));
    assert_eq!(field.range(), TextRange { start: 0, end: 16 }, "the newer token runs");
    assert_eq!(menus_of(&out), callout, "{:?}", out.requests);
}

#[test]
fn a_focus_round_trip_or_a_window_blur_ends_the_menus_token() {
    // A to B and back to A in the same batch as the old token.
    let (a, b) = (Point { x: 60.0, y: 40.0 }, Point { x: 30.0, y: 120.0 });
    let mut engine = two_inputs("line", "");
    let initial = engine.state(ROOT, "arange");
    click(&mut engine, 3.0, 1, a.x, a.y);
    let out = tick(&mut engine, 3.5);
    let on_a = engine.find(&format!("{ROOT}/a"));
    assert_eq!(engine.focused(), on_a, "the click focuses a");
    let opened = last_session(&out).expect("a's first text session");
    assert_ne!(opened.selection, TextRange { start: 0, end: 10 }, "the click puts no whole range");
    let before = engine.state(ROOT, "arange");
    assert_ne!(before, initial, "a's selection binding is live");
    let token = token_of(&secondary_click(&mut engine, 4.0, 3, a)).expect("a's menu token");
    click(&mut engine, 5.0, 5, b.x, b.y);
    click(&mut engine, 5.2, 7, a.x, a.y);
    engine.send(select_all_message(5.4, 9, Some(token)));
    let out = tick(&mut engine, 5.5);
    assert_eq!(engine.focused(), on_a, "the focus is back on a");
    assert_eq!(engine.state(ROOT, "a"), Some(text("alpha beta")));
    assert_eq!(engine.state(ROOT, "arange"), before, "the old token selects nothing");
    assert_eq!(menus_of(&out), vec![], "{:?}", out.requests);

    // A window blur, with the focus kept.
    let point = Point { x: 30.0, y: 38.0 };
    let mut field = Field::new("alpha beta gamma", "line", 320, "");
    let token = token_of(&field.long_press(7, point)).expect("the callout's token");
    let focused = field.engine.focused();
    for window_focused in [false, true] {
        field.now += 10.0;
        let update =
            EnvironmentUpdate { window_focused: Some(window_focused), ..EnvironmentUpdate::default() };
        field.engine.send(Message { t: field.now, body: MessageBody::Environment(update) });
        field.tick_at(field.now + 0.01);
    }
    let before = field.session.as_ref().map(|s| s.selection);
    let out = field.select_all(Some(token));
    assert_eq!(field.session.as_ref().map(|s| s.selection), before);
    assert_eq!(field.engine.focused(), focused);
    assert_eq!(menus_of(&out), vec![], "{:?}", out.requests);
}

#[test]
fn a_menu_select_all_runs_on_its_own_unfocused_target() {
    use desen_frame::EditCommand::{Paste, SelectAll};
    use desen_frame::EditMenuKind::Menu;
    let (a, b) = (Point { x: 30.0, y: 40.0 }, Point { x: 30.0, y: 120.0 });
    let mut engine = two_inputs("line", "");
    click(&mut engine, 3.0, 1, b.x, b.y);
    tick(&mut engine, 3.5);
    let on_b = engine.find(&format!("{ROOT}/b"));
    assert_eq!(engine.focused(), on_b, "the click focuses b");
    let out = secondary_click(&mut engine, 4.0, 3, a);
    assert_eq!(menus_of(&out), vec![(Menu, vec![Paste, SelectAll])], "a's menu while b has the focus");
    assert_eq!(engine.focused(), on_b, "a secondary press keeps the focus");
    let token = token_of(&out).expect("the menu's token");
    engine.send(select_all_message(5.0, 5, Some(token)));
    let out = tick(&mut engine, 5.5);
    assert_ne!(engine.focused(), on_b, "the menu's target takes the focus");
    let session = last_session(&out).expect("a's text session");
    assert_eq!((session.value.as_str(), session.selection), ("alpha beta", TextRange { start: 0, end: 10 }));
    assert_eq!(menus_of(&out), vec![], "a context menu does not show again: {:?}", out.requests);
    // The token was used.
    click(&mut engine, 6.0, 6, b.x, b.y);
    tick(&mut engine, 6.5);
    engine.send(select_all_message(7.0, 8, Some(token)));
    let out = tick(&mut engine, 7.5);
    assert_eq!(engine.focused(), on_b);
    assert_eq!(menus_of(&out), vec![], "{:?}", out.requests);
    assert!(last_session(&out).is_none_or(|s| s.value == "gamma"), "{:?}", out.requests);
}

#[test]
fn a_menu_token_ends_when_its_background_target_stops_being_an_editable_input() {
    let (a, b) = (Point { x: 30.0, y: 40.0 }, Point { x: 30.0, y: 120.0 });
    // F1, in the same batch as the old token, takes `a` out of the text
    // inputs or makes it not editable; `a` stays focusable either way.
    let focusable = "    interaction.focus.focusable: true\n";
    for (kind, rules) in [
        ("$locked ? none : line", focusable.to_string()),
        ("line", format!("    input.editable: $locked ? false : true\n{focusable}")),
    ] {
        let mut engine = two_inputs(kind, &rules);
        click(&mut engine, 3.0, 1, b.x, b.y);
        tick(&mut engine, 3.5);
        let unselected = engine.state(ROOT, "brange");
        engine.send(text_event(4.0, 3, TextEvent::Select { range: TextRange { start: 0, end: 2 } }));
        tick(&mut engine, 4.5);
        let selected = engine.state(ROOT, "brange");
        assert_ne!(selected, unselected, "{kind:?}: b's selection reaches its readout");
        let on_b = engine.find(&format!("{ROOT}/b"));
        assert_eq!(engine.focused(), on_b, "{kind:?}: the click focuses b");
        let token = token_of(&secondary_click(&mut engine, 5.0, 5, a)).expect("a's menu token");
        engine.send(key(6.0, 7, "F1", false));
        engine.send(select_all_message(6.1, 8, Some(token)));
        let out = tick(&mut engine, 6.5);
        assert_eq!(engine.focused(), on_b, "{kind:?}: the old token does not move the focus to a");
        assert_eq!(menus_of(&out), vec![], "{kind:?}: {:?}", out.requests);
        assert_eq!(engine.state(ROOT, "brange"), selected, "{kind:?}: b keeps its selection");
        assert!(last_session(&out).is_none_or(|s| s.value == "gamma"), "{kind:?}: {:?}", out.requests);
    }
}

#[test]
fn a_menu_select_all_asks_the_fresh_callout_for_the_current_rows() {
    use desen_frame::EditCommand::{Copy, Paste, SelectAll};
    use desen_frame::EditMenuKind::Callout;
    let point = Point { x: 30.0, y: 38.0 };
    for (rules, commands) in [
        ("    input.readonly: true\n", vec![Copy, SelectAll]),
        ("    input.secure-entry: true\n", vec![Paste, SelectAll]),
    ] {
        let mut field = Field::new("alpha beta gamma", "line", 320, rules);
        let token = token_of(&field.long_press(7, point)).expect("the callout's token");
        let out = field.select_all(Some(token));
        assert_eq!(
            field.range(),
            TextRange { start: 0, end: 16 },
            "{rules:?}: readonly and secure still select"
        );
        assert_eq!(menus_of(&out), vec![(Callout, commands)], "{rules:?}: {:?}", out.requests);
    }
    // A handler of the same batch made it secure: its editing session goes
    // on, and the fresh callout has the current rows' commands.
    let mut field = Field::new("alpha beta gamma", "line", 320, "    input.secure-entry: $covered\n");
    let token = token_of(&field.long_press(7, point)).expect("the callout's token");
    let out = field.cover_and_select_all(token);
    assert_eq!(field.range(), TextRange { start: 0, end: 16 });
    assert_eq!(menus_of(&out), vec![(Callout, vec![Paste, SelectAll])], "{:?}", out.requests);

    // Made readonly, its editing session ends with a commit: the old token
    // selects nothing, and a new menu's token runs with the readonly commands.
    let mut field = Field::new("alpha beta gamma", "line", 320, "    input.readonly: $covered\n");
    let token = token_of(&field.long_press(7, point)).expect("the callout's token");
    let out = field.cover_and_select_all(token);
    assert_eq!(menus_of(&out), vec![], "{:?}", out.requests);
    let selection = field.session.as_ref().map(|s| s.selection);
    assert_ne!(selection, Some(TextRange { start: 0, end: 16 }), "the old token selects nothing");
    field.wait(1000.0);
    let token = token_of(&field.long_press(8, point)).expect("the readonly input's callout");
    let out = field.select_all(Some(token));
    assert_eq!(field.range(), TextRange { start: 0, end: 16 });
    assert_eq!(menus_of(&out), vec![(Callout, vec![Copy, SelectAll])], "{:?}", out.requests);
}

#[test]
fn a_touch_selection_endpoint_extends_the_range_and_respects_readonly() {
    for readonly in [false, true] {
        let rules = if readonly { "    input.readonly: true\n" } else { "" };
        let mut field = Field::new("alpha beta gamma", "line", 320, rules);
        let point = Point { x: 30.0, y: 38.0 };
        field.finger(PointerPhase::Down, 7, point);
        field.wait(500.0);
        assert_eq!(field.count("holds"), Some(n(1.0)));
        let target = field.select(0, 10);
        let origin = field.select(0, 5);
        let from = handle(&origin);
        let to = translated(from, &origin, &target);
        field.finger(PointerPhase::Up, 7, point);
        field.finger(PointerPhase::Down, 8, from);
        field.finger(PointerPhase::Move, 8, to);
        assert_eq!(
            field.range(),
            TextRange { start: 0, end: 10 },
            "the handle moves before release: readonly={readonly}, from={from:?}, to={to:?}, claim={:?}, capture={:?}",
            field.engine.input.claim(),
            field.engine.input.capture_target(),
        );
        field.finger(PointerPhase::Up, 8, to);
        assert_eq!(field.range(), TextRange { start: 0, end: 10 });
        assert_eq!(field.count("taps"), Some(n(0.0)), "a handle does not activate the input again");
        assert_eq!(field.count("clicks"), Some(n(0.0)));
        field.text(TextEvent::Insert { text: "X".into() });
        let expected = if readonly { "alpha beta gamma" } else { "X gamma" };
        assert_eq!(field.count("value"), Some(text(expected)));
    }
}

#[test]
fn a_direct_caret_drag_uses_the_real_unicode_rtl_and_wrapped_text_geometry() {
    for (value, normalized, kind, width, rules, offset, expected) in [
        ("a🙂é z", "a🙂é z", "line", 320, "", 3, "a🙂éX z"),
        ("אבג דהו", "אבג דהו", "line", 320, "    layout.direction: rtl\n", 2, "אבXג דהו"),
        (
            "alpha beta gamma delta",
            "alpha beta gamma delta",
            "multiline",
            100,
            "",
            17,
            "alpha beta gamma Xdelta",
        ),
    ] {
        let mut field = Field::new(value, kind, width, rules);
        assert_eq!(field.count("value"), Some(text(normalized)), "the source value is NFC");
        field.open();
        let target = field.select(offset, offset);
        let origin = field.select(0, 0);
        if kind == "multiline" {
            assert!(target.caret.y > origin.caret.y, "the fixture actually wraps onto another line");
        }
        let from = caret_center(&origin);
        let to = translated(from, &origin, &target);
        field.finger(PointerPhase::Down, 8, from);
        field.finger(PointerPhase::Move, 8, to);
        assert_eq!(field.range(), TextRange { start: offset, end: offset }, "{value:?}");
        field.finger(PointerPhase::Up, 8, to);
        field.text(TextEvent::Insert { text: "X".into() });
        assert_eq!(field.count("value"), Some(text(expected)), "{value:?}");
    }
}

#[test]
fn a_long_press_has_its_own_timer_task_and_equal_time_input_runs_first() {
    let point = Point { x: 30.0, y: 38.0 };
    let mut field = Field::new("alpha beta", "line", 320, "");
    field.queue_finger_at(1000.0, PointerPhase::Down, 7, point);
    field.tick_at(1001.0);
    let moved = field.queue_finger_at(1501.0, PointerPhase::Move, 7, point);
    let out = field.tick_at(1502.0);
    assert_eq!(field.count("holds"), Some(n(1.0)), "the queued hold matures before the later move");
    assert_eq!(field.range(), TextRange { start: 0, end: 5 });
    let result = out.inputs.iter().find(|result| result.id == moved).expect("the move result");
    assert!(!result.text_input, "the timer's text activation does not belong to the later move");
    assert!(out.inputs.iter().all(|result| !result.text_input));

    for (phase, elapsed) in [
        (PointerPhase::Up, 499.0),
        (PointerPhase::Up, 500.0),
        (PointerPhase::Cancel, 499.0),
        (PointerPhase::Cancel, 500.0),
    ] {
        let mut field = Field::new("alpha beta", "line", 320, "");
        field.queue_finger_at(1000.0, PointerPhase::Down, 7, point);
        field.tick_at(1001.0);
        field.queue_finger_at(1000.0 + elapsed, phase, 7, point);
        field.tick_at(1600.0);
        assert_eq!(field.count("holds"), Some(n(0.0)), "{phase:?} at {elapsed} ms precedes the timer");
        let taps = if phase == PointerPhase::Up { 1.0 } else { 0.0 };
        assert_eq!(field.count("taps"), Some(n(taps)));
    }

    // The task list was already built when this down creates its timer.
    // Even a later up in the same frame precedes that timer's eligibility.
    let mut field = Field::new("alpha beta", "line", 320, "");
    field.queue_finger_at(1000.0, PointerPhase::Down, 7, point);
    field.queue_finger_at(1501.0, PointerPhase::Up, 7, point);
    field.tick_at(1600.0);
    assert_eq!(field.count("holds"), Some(n(0.0)));
    assert_eq!(field.count("taps"), Some(n(1.0)));
    assert_eq!(field.count("clicks"), Some(n(1.0)));
    field.wait(1.0);
    assert_eq!(field.count("holds"), Some(n(0.0)), "the up cancelled the newly created timer");

    // A snapshotted timer belongs to its press, not just its pointer ID.
    let mut field = Field::new("alpha beta", "line", 320, "");
    field.queue_finger_at(1000.0, PointerPhase::Down, 7, point);
    field.tick_at(1001.0);
    field.queue_finger_at(1400.0, PointerPhase::Cancel, 7, point);
    field.queue_finger_at(1401.0, PointerPhase::Down, 7, point);
    field.queue_finger_at(1902.0, PointerPhase::Up, 7, point);
    field.tick_at(2000.0);
    assert_eq!(field.count("holds"), Some(n(0.0)), "the cancelled press's timer cannot own the new press");
    assert_eq!(field.count("taps"), Some(n(1.0)));
    field.wait(1.0);
    assert_eq!(field.count("holds"), Some(n(0.0)));
}

#[test]
fn a_long_press_observes_its_own_clock_bucket_before_later_coalesced_clock_tasks() {
    let source = r#"thing app
  geometry.size.width: 400
  geometry.size.height: 300
  structure.screen: true
  state.local: { $holds = 0, $step: time?, $direct: time?, $task: time?, $lastClockTask: time? }
  state.derived: { $clock = now(100ms) }
  logic.when($clock, changes): set $lastClockTask = now()

  thing field
    geometry.size.width: 320
    geometry.size.height: 100
    input.type: line
    input.value: "alpha beta"
    interaction.gesture.long-press: [increment $holds, set $step = $clock, set $direct = now(100ms), set $task = now()]
"#;
    let mut field = Field { engine: running_app(source), now: 10.0, next: 1, session: None, frame: None };
    field.queue_finger_at(10.0, PointerPhase::Down, 7, Point { x: 30.0, y: 38.0 });
    field.tick_at(10.1);
    field.tick_at(1001.0);
    assert_eq!(field.count("holds"), Some(n(1.0)), "the already armed timer runs once");
    assert_eq!(field.count("step"), Some(Value::Time(500.0)), "the subscribed clock is current at the hold");
    assert_eq!(
        field.count("direct"),
        Some(Value::Time(500.0)),
        "the direct action read uses the same bucket"
    );
    assert_eq!(field.count("task"), Some(Value::Time(510.0)), "now() is the press's actual deadline");
    assert_eq!(field.count("clock"), Some(Value::Time(1000.0)), "the later clock still catches up");
}

#[test]
fn a_pure_touch_caret_drag_keeps_autoscrolling_while_the_finger_is_stationary_at_the_edge() {
    let value = "alpha beta gamma delta ".repeat(8);
    let mut field = Field::new(&value, "line", 100, "");
    field.open();
    let target = field.select(2, 2);
    let origin = field.select(0, 0);
    let from = caret_center(&origin);
    let to = translated(from, &origin, &target);
    field.finger(PointerPhase::Down, 8, from);
    field.finger(PointerPhase::Move, 8, to);
    assert_eq!(field.range(), TextRange { start: 2, end: 2 }, "the real touch caret first moves");

    let edge = Point { x: 180.0, y: to.y };
    let at_edge = field.finger(PointerPhase::Move, 8, edge);
    assert!(at_edge.schedule.vsync, "the edge requests another frame");
    let before = field.range().end;
    let next = field.wait(16.0);
    let middle = field.range().end;
    assert!(next.schedule.vsync);
    assert!(middle > before, "a tick without any new pointer input advances the caret");
    let later = field.wait(16.0);
    assert!(later.schedule.vsync);
    assert!(field.range().end > middle, "a second stationary frame keeps advancing");
    assert_eq!(field.count("value"), Some(text(&value)), "autoscroll never edits the value");
    field.finger(PointerPhase::Up, 8, edge);
    let stopped = field.range();
    field.wait(32.0);
    assert_eq!(field.range(), stopped, "release ends the scrolling gesture");
}

#[test]
fn a_cancelled_caret_drag_cannot_resume_after_cancel_a_second_contact_or_window_blur() {
    for guard in ["cancel", "second-contact", "window-blur", "editing-loss", "focus-loss"] {
        let rules = match guard {
            "editing-loss" => "    input.editable: not $covered\n    interaction.focus.focusable: true\n",
            "focus-loss" => {
                "    interaction.keyboard.key(\"F2\"): focus @other\n\n  thing other\n    geometry.position.x: 350\n    geometry.position.y: 220\n    geometry.size: 24\n    interaction.focus.focusable: true\n"
            }
            _ => "",
        };
        let mut field = Field::new("alpha beta", "line", 320, rules);
        field.open();
        let further = field.select(8, 8);
        let target = field.select(5, 5);
        let origin = field.select(0, 0);
        let from = caret_center(&origin);
        let to = translated(from, &origin, &target);
        let after = translated(from, &origin, &further);
        field.finger(PointerPhase::Down, 8, from);
        field.finger(PointerPhase::Move, 8, to);
        assert_eq!(field.range(), TextRange { start: 5, end: 5 }, "the handle first moves: {guard}");
        match guard {
            "cancel" => {
                field.finger(PointerPhase::Cancel, 8, to);
            }
            "second-contact" => {
                field.finger(PointerPhase::Down, 9, Point { x: 350.0, y: 220.0 });
            }
            "editing-loss" | "focus-loss" => {
                field.now += 10.0;
                let name = if guard == "editing-loss" { "F1" } else { "F2" };
                field.engine.send(key(field.now, field.next, name, false));
                field.next += 1;
                field.tick_at(field.now + 0.01);
                if guard == "editing-loss" {
                    let owner = field.engine.find(&format!("{ROOT}/field")).unwrap();
                    assert_eq!(
                        field.engine.focused(),
                        Some(owner),
                        "this case isolates editing loss from focus loss"
                    );
                    assert!(!field.session.as_ref().unwrap().editable);
                }
            }
            _ => {
                field.now += 10.0;
                field.engine.send(Message {
                    t: field.now,
                    body: MessageBody::Environment(EnvironmentUpdate {
                        window_focused: Some(false),
                        ..EnvironmentUpdate::default()
                    }),
                });
                field.tick_at(field.now + 0.01);
            }
        }
        field.finger(PointerPhase::Move, 8, after);
        field.finger(PointerPhase::Up, 8, after);
        assert_ne!(field.engine.input.claim(), Some(crate::interaction::pointer::ClaimKind::TextSelection));
        if guard == "focus-loss" {
            let field_id = field.engine.find(&format!("{ROOT}/field")).unwrap();
            assert_ne!(field.engine.focused(), Some(field_id));
            assert!(field.session.is_none(), "the old native text session closed");
            assert_eq!(field.count("value"), Some(text("alpha beta")));
            field.wait(600.0);
            assert_eq!(field.count("holds"), Some(n(0.0)), "a cancelled caret leaves no long-press timer");
            continue;
        }
        if guard == "editing-loss" {
            field.now += 10.0;
            field.engine.send(key(field.now, field.next, "F3", false));
            field.next += 1;
            field.tick_at(field.now + 0.01);
        }
        assert_eq!(field.range(), TextRange { start: 5, end: 5 }, "the ended capture stays ended: {guard}");
        field.wait(600.0);
        assert_eq!(field.count("holds"), Some(n(0.0)), "a handle never leaves a long-press timer: {guard}");
    }
}

#[test]
fn a_vertical_caret_without_a_circle_can_be_picked_up_and_regrabbed_at_every_display_density() {
    use crate::interaction::pointer::ClaimKind::TextSelection;
    for (shell, os) in [
        (desen_frame::ShellKind::Web, desen_frame::Os::Ios),
        (desen_frame::ShellKind::Web, desen_frame::Os::Android),
        (desen_frame::ShellKind::Native, desen_frame::Os::Macos),
    ] {
        for (density, scale) in [(1.0, 1), (2.0, 1), (3.0, 1), (1.0, 2), (3.0, 2)] {
            let rules = format!("    geometry.transform.origin: 0%\n    geometry.transform.scale: {scale}\n");
            let mut field = Field::new("alpha beta gamma", "line", 320, &rules);
            field.environment(density, shell, os);
            field.open();
            let later = field.select(8, 8);
            let target = field.select(5, 5);
            let origin = field.select(0, 0);
            assert!(painted_selection_circles(&field).is_empty(), "a collapsed caret has no blue circle");
            let center = caret_center(&origin);
            let from = Point { x: center.x + 18.0, y: center.y };
            let to = translated(from, &origin, &target);
            field.finger(PointerPhase::Down, 8, from);
            assert_ne!(
                field.engine.input.claim(),
                Some(TextSelection),
                "a caret pickup waits for an actual drag: density={density}"
            );
            field.finger(PointerPhase::Move, 8, from);
            assert_eq!(field.range(), TextRange { start: 0, end: 0 }, "pickup preserves the finger offset");
            assert_ne!(field.engine.input.claim(), Some(TextSelection), "a stationary touch remains a tap");
            field.finger(PointerPhase::Move, 8, to);
            assert_eq!(
                field.engine.input.claim(),
                Some(TextSelection),
                "the real drag claims text selection"
            );
            assert_eq!(field.range(), TextRange { start: 5, end: 5 }, "density={density}");
            field.finger(PointerPhase::Up, 8, to);

            let current = field.session.clone().unwrap();
            let center = caret_center(&current);
            let from = Point { x: center.x - 18.0, y: center.y };
            let to = translated(from, &current, &later);
            field.finger(PointerPhase::Down, 9, from);
            assert_ne!(
                field.engine.input.claim(),
                Some(TextSelection),
                "the released caret waits for the next drag"
            );
            field.finger(PointerPhase::Move, 9, from);
            assert_eq!(field.range(), TextRange { start: 5, end: 5 });
            field.finger(PointerPhase::Move, 9, to);
            assert_eq!(
                field.engine.input.claim(),
                Some(TextSelection),
                "the released caret can be regrabbed"
            );
            field.finger(PointerPhase::Up, 9, to);
            assert_eq!(field.range(), TextRange { start: 8, end: 8 });
            assert_eq!(field.count("taps"), Some(n(1.0)), "only the initial editing tap activates the input");
            assert_eq!(field.count("clicks"), Some(n(1.0)));
            field.text(TextEvent::Insert { text: "X".into() });
            assert_eq!(field.count("value"), Some(text("alpha beXta gamma")));

            for (value, kind, origin_offset, target_offset, expected) in [
                ("alpha beta", "line", 0, 1, "aXlpha beta"),
                ("", "line", 0, 0, "X"),
                ("a\n\nb", "multiline", 1, 2, "a\nX\nb"),
            ] {
                let mut field = Field::new(value, kind, 320, &rules);
                field.environment(density, shell, os);
                field.open();
                let target = field.select(target_offset, target_offset);
                let origin = field.select(origin_offset, origin_offset);
                let point = Point {
                    x: target.caret.x + target.caret.width / 2.0,
                    y: target.caret.y + target.caret.height / 8.0,
                };
                let caret = origin.caret;
                let dx = (caret.x - point.x).max(0.0).max(point.x - caret.x - caret.width);
                let dy = (caret.y - point.y).max(0.0).max(point.y - caret.y - caret.height);
                assert!(
                    dx.hypot(dy) < 22.0,
                    "the real text-row point lies in the caret's finger target: {value:?}, density={density}"
                );
                assert!(painted_selection_circles(&field).is_empty());
                for contact in [8, 9] {
                    // These are separate caret taps, not a word-selecting
                    // multi-tap within MULTI_CLICK's 500 ms window.
                    field.wait(501.0);
                    field.finger(PointerPhase::Down, contact, point);
                    assert_ne!(
                        field.engine.input.claim(),
                        Some(TextSelection),
                        "the caret target leaves ordinary and empty text rows tappable: {value:?}, density={density}"
                    );
                    let release = field.next;
                    let out = field.finger(PointerPhase::Up, contact, point);
                    assert!(
                        out.inputs.iter().any(|result| result.id == release && result.text_input),
                        "each real tap, including an unchanged caret, activates text input: {value:?}, density={density}"
                    );
                    assert_eq!(field.range(), TextRange { start: target_offset, end: target_offset });
                }
                assert_eq!(field.count("taps"), Some(n(3.0)));
                assert_eq!(field.count("clicks"), Some(n(3.0)));
                field.text(TextEvent::Insert { text: "X".into() });
                assert_eq!(field.count("value"), Some(text(expected)), "{value:?}, density={density}");
            }

            let rules = format!("{rules}    interaction.pointer.press: if $covered then prevent\n");
            let mut protected = Field::new("alpha beta", "line", 320, &rules);
            protected.environment(density, shell, os);
            protected.open();
            let at = caret_center(&protected.select(0, 0));
            protected.finger(PointerPhase::Down, 8, at);
            protected.wait(500.0);
            assert_eq!(
                protected.range(),
                TextRange { start: 0, end: 5 },
                "pending caret drag still permits long-press"
            );
            protected.finger(PointerPhase::Up, 8, at);
            assert_eq!(protected.count("holds"), Some(n(1.0)));
            assert_eq!(protected.count("taps"), Some(n(1.0)), "long-press is not an extra tap");
            assert_eq!(protected.count("clicks"), Some(n(1.0)));
            let target = protected.select(5, 5);
            let origin = protected.select(0, 0);
            let from = caret_center(&origin);
            let to = translated(from, &origin, &target);
            protected.now += 10.0;
            protected.engine.send(key(protected.now, protected.next, "F1", false));
            protected.next += 1;
            protected.tick_at(protected.now + 0.01);
            protected.finger(PointerPhase::Down, 9, from);
            protected.finger(PointerPhase::Move, 9, to);
            assert_ne!(
                protected.engine.input.claim(),
                Some(TextSelection),
                "prevent cancels the pending caret's default"
            );
            let out = protected.finger(PointerPhase::Up, 9, to);
            assert!(out.inputs.iter().all(|result| !result.text_input));
            assert_eq!(protected.range(), TextRange { start: 0, end: 0 });
            assert_eq!(protected.count("value"), Some(text("alpha beta")));
        }
    }
}

#[test]
fn nearby_selection_endpoints_keep_the_nearest_end_and_its_fixed_anchor_while_crossing() {
    let mut field = Field::with_text_size("abcdefghi", "line", 320, 6, "");
    field.open();
    let zero = field.select(0, 0);
    let two = field.select(2, 2);
    let five = field.select(5, 5);
    let six = field.select(6, 6);
    let start = field.select(1, 1);
    let end = field.select(3, 3);
    let gap = end.caret.x - start.caret.x;
    assert!(gap > 0.0 && gap < 8.0, "the authored small text has nearby selection endpoints");
    field.select(1, 3);
    let center = selection_handle(&start, false);
    let other = handle(&end);
    assert!((center.x - other.x).hypot(center.y - other.y) < 44.0, "their finger targets really overlap");
    let from = Point { x: center.x + gap * 0.3, y: center.y };
    field.finger(PointerPhase::Down, 8, from);
    field.finger(PointerPhase::Move, 8, translated(from, &start, &two));
    assert_eq!(
        field.range(),
        TextRange { start: 2, end: 3 },
        "the nearest start endpoint moves; the opposite end stays at three"
    );
    field.finger(PointerPhase::Move, 8, translated(from, &start, &five));
    assert_eq!(field.range(), TextRange { start: 3, end: 5 }, "crossing preserves the original opposite end");
    field.finger(PointerPhase::Move, 8, translated(from, &start, &zero));
    assert_eq!(field.range(), TextRange { start: 0, end: 3 });
    let to = translated(from, &start, &two);
    field.finger(PointerPhase::Move, 8, to);
    field.finger(PointerPhase::Up, 8, to);
    assert_eq!(field.range(), TextRange { start: 2, end: 3 }, "the range can shrink again before release");

    let center = handle(&end);
    let from = Point { x: center.x + 1.0, y: center.y };
    let to = translated(from, &end, &six);
    field.finger(PointerPhase::Down, 9, from);
    field.finger(PointerPhase::Move, 9, to);
    field.finger(PointerPhase::Up, 9, to);
    assert_eq!(
        field.range(),
        TextRange { start: 2, end: 6 },
        "the other endpoint is independently regrabbable"
    );
    assert_eq!(field.count("taps"), Some(n(1.0)));
    assert_eq!(field.count("clicks"), Some(n(1.0)));
    field.text(TextEvent::Insert { text: "X".into() });
    assert_eq!(field.count("value"), Some(text("abXghi")));
}

#[test]
fn a_caret_finger_target_respects_the_authored_clip_and_other_controls() {
    use crate::interaction::pointer::ClaimKind::TextSelection;
    for guard in ["clip", "neighbor"] {
        let mut rules = "    appearance.clipping: true\n".to_owned();
        if guard == "neighbor" {
            rules.push_str("\n  thing neighbor\n    geometry.position.x: 40\n    geometry.position.y: 28\n    geometry.size.width: 24\n    geometry.size.height: 64\n    interaction.pointer.click: set $clicks = $clicks + 100\n");
        }
        let mut field = Field::new("alpha beta", "line", 320, &rules);
        field.open();
        let target = field.select(5, 5);
        let origin = field.select(0, 0);
        let center = caret_center(&origin);
        let from = center;
        field.finger(PointerPhase::Down, 8, from);
        assert_ne!(field.engine.input.claim(), Some(TextSelection), "a caret waits for a drag");
        let to = translated(from, &origin, &target);
        field.finger(PointerPhase::Move, 8, to);
        assert_eq!(
            field.engine.input.claim(),
            Some(TextSelection),
            "the caret's larger pickup works inside the clip"
        );
        assert_eq!(field.range(), TextRange { start: 5, end: 5 });
        field.finger(PointerPhase::Cancel, 8, to);
        field.select(0, 0);

        let blocked = Point { x: center.x + if guard == "clip" { -18.0 } else { 18.0 }, y: center.y };
        field.finger(PointerPhase::Down, 9, blocked);
        field.finger(PointerPhase::Move, 9, Point { x: blocked.x + 30.0, y: blocked.y });
        assert_ne!(field.engine.input.claim(), Some(TextSelection), "the {guard} owns this point");
        field.finger(PointerPhase::Move, 9, blocked);
        assert_eq!(field.range(), TextRange { start: 0, end: 0 });
        field.finger(PointerPhase::Up, 9, blocked);
        assert_eq!(field.count("clicks"), Some(n(if guard == "neighbor" { 101.0 } else { 1.0 })));
        assert_eq!(field.count("value"), Some(text("alpha beta")));
    }
}

#[test]
fn selection_circles_paint_and_pick_up_above_normal_content_without_crossing_authored_clips() {
    use crate::interaction::pointer::ClaimKind::TextSelection;
    let circle_color = FramePaint::Solid(Rgba8::new(0x12, 0x65, 0xAB, 255));
    let cover_color = FramePaint::Solid(Rgba8::new(255, 0, 255, 255));
    for (density, scale) in [(1.0, 1), (3.0, 1), (1.0, 2), (3.0, 2)] {
        let rules = format!(
            "    geometry.transform.origin: 0%
    geometry.transform.scale: {scale}
    appearance.border.width: 4
    appearance.clipping: true

  thing cover
    geometry.position.x: 20
    geometry.position.y: 20
    geometry.size.width: 320
    geometry.size.height: 140
    existence.visible: $covered
    appearance.fill.color: #FF00FF
    interaction.pointer.click: set $clicks = $clicks + 100
"
        );
        let mut field = Field::new("alpha beta gamma", "line", 320, &rules);
        field.environment(density, desen_frame::ShellKind::Web, desen_frame::Os::Ios);
        field.open();
        let target = field.select(2, 2);
        let start = field.select(0, 0);
        field.select(0, 5);
        field.now += 10.0;
        field.engine.send(key(field.now, field.next, "F1", false));
        field.next += 1;
        field.tick_at(field.now + 0.01);

        let circles = painted_selection_circles(&field);
        assert_eq!(circles.len(), 2, "a real selection paints exactly its two circles");
        for circle in &circles {
            assert_eq!(circle.bounds.width, 12.0, "density={density}, scale={scale}");
            assert_eq!(circle.bounds.height, 12.0);
        }
        let mut painted = Vec::new();
        parts(&field.frame.as_ref().unwrap().root, &mut painted);
        let cover = painted
            .iter()
            .position(|part| matches!(part, PartKind::Rect(rect) if rect.fill == Some(cover_color.clone())))
            .expect("the authored cover is painted");
        let circles: Vec<_> = painted
            .iter()
            .enumerate()
            .filter_map(|(index, part)| match part {
                PartKind::Rect(rect)
                    if rect.fill == Some(circle_color.clone())
                        && rect.radii.iter().all(|radius| radius.x > 0.0 && radius.y > 0.0) =>
                {
                    Some(index)
                }
                _ => None,
            })
            .collect();
        assert!(
            circles.iter().all(|index| *index > cover),
            "selection circles paint above later normal content: density={density}, scale={scale}"
        );
        assert_eq!(
            painted
                .iter()
                .skip(cover + 1)
                .filter(
                    |part| matches!(part, PartKind::Rect(rect) if rect.fill == Some(circle_color.clone()))
                )
                .count(),
            4,
            "both circles and both blue bars share the interaction plane above the cover"
        );

        let from = selection_handle(&start, false);
        let to = translated(from, &start, &target);
        field.finger(PointerPhase::Down, 8, from);
        assert_eq!(
            field.engine.input.claim(),
            Some(TextSelection),
            "the visible overlay circle owns its touch"
        );
        field.finger(PointerPhase::Move, 8, to);
        assert_eq!(field.range(), TextRange { start: 2, end: 5 });
        field.finger(PointerPhase::Up, 8, to);
        assert_eq!(field.count("clicks"), Some(n(1.0)), "the covered normal content did not receive a click");

        if scale == 1 {
            field.select(0, 5);
            let outside_clip = Point { x: from.x - 18.0, y: from.y };
            let owner = bounds(&field.engine, field.engine.find(&format!("{ROOT}/field")).unwrap());
            assert!(
                f64::from(outside_clip.x) < owner.x,
                "the actual finger target crosses the authored clip"
            );
            field.finger(PointerPhase::Down, 9, outside_clip);
            field.finger(PointerPhase::Move, 9, Point { x: outside_clip.x + 30.0, y: outside_clip.y });
            assert_ne!(
                field.engine.input.claim(),
                Some(TextSelection),
                "the common layer keeps authored clipping"
            );
            field.finger(PointerPhase::Cancel, 9, outside_clip);
            assert_eq!(field.range(), TextRange { start: 0, end: 5 });
        } else {
            let end = field.select(16, 16);
            field.select(0, 16);
            let center = handle(&end);
            let outside_ancestor = Point { x: center.x + 18.0, y: center.y };
            let root = bounds(&field.engine, field.engine.find(ROOT).unwrap());
            let owner = bounds(&field.engine, field.engine.find(&format!("{ROOT}/field")).unwrap());
            assert!(f64::from(outside_ancestor.x) > root.x + root.width);
            assert!(f64::from(outside_ancestor.x) < owner.x + owner.width);
            field.finger(PointerPhase::Down, 9, outside_ancestor);
            assert_ne!(
                field.engine.input.claim(),
                Some(TextSelection),
                "the common layer keeps the ancestor's clip"
            );
            field.finger(PointerPhase::Cancel, 9, outside_ancestor);
            assert_eq!(field.range(), TextRange { start: 0, end: 16 });
        }

        let cover = bounds(&field.engine, field.engine.find(&format!("{ROOT}/cover")).unwrap());
        let ordinary =
            Point { x: (cover.x + cover.width - 10.0) as f32, y: (cover.y + cover.height / 2.0) as f32 };
        field.finger(PointerPhase::Down, 10, ordinary);
        assert_ne!(field.engine.input.claim(), Some(TextSelection));
        field.finger(PointerPhase::Up, 10, ordinary);
        assert_eq!(
            field.count("clicks"),
            Some(n(101.0)),
            "normal content outside the handles is still clickable"
        );
        assert_eq!(field.count("value"), Some(text("alpha beta gamma")));
    }
}

#[test]
fn the_visible_part_of_a_tall_caret_remains_draggable_when_its_middle_is_clipped() {
    use crate::interaction::pointer::ClaimKind::TextSelection;
    for density in [1.0, 3.0] {
        let mut field = Field::with_text_size("abcd", "line", 320, 300, "");
        field.environment(density, desen_frame::ShellKind::Web, desen_frame::Os::Ios);
        field.open();
        let target = field.select(1, 1);
        let origin = field.select(0, 0);
        let owner = bounds(&field.engine, field.engine.find(&format!("{ROOT}/field")).unwrap());
        let content_top = (owner.y + 8.0) as f32;
        let content_bottom = (owner.y + owner.height - 8.0) as f32;
        let visible_top = origin.caret.y.max(content_top);
        let visible_bottom = (origin.caret.y + origin.caret.height).min(content_bottom);
        assert!(visible_top < visible_bottom, "a real piece of the tall vertical caret is visible");
        assert!(caret_center(&origin).y > content_bottom, "its middle is outside the input's text viewport");
        assert!(painted_selection_circles(&field).is_empty());
        let from =
            Point { x: origin.caret.x + origin.caret.width / 2.0, y: (visible_top + visible_bottom) / 2.0 };
        let to = translated(from, &origin, &target);
        field.finger(PointerPhase::Down, 8, from);
        assert_ne!(field.engine.input.claim(), Some(TextSelection));
        field.finger(PointerPhase::Move, 8, to);
        assert_eq!(field.engine.input.claim(), Some(TextSelection), "visible caret geometry starts the drag");
        assert_eq!(field.range(), TextRange { start: 1, end: 1 });
        field.finger(PointerPhase::Up, 8, to);
        assert_eq!(field.count("taps"), Some(n(1.0)));
        assert_eq!(field.count("clicks"), Some(n(1.0)));
        field.text(TextEvent::Insert { text: "X".into() });
        assert_eq!(field.count("value"), Some(text("aXbcd")));

        let value = "alpha beta gamma delta";
        let mut clipped = Field::new(
            value,
            "line",
            320,
            "    geometry.transform.origin: 0%\n    geometry.transform.scale: 2\n",
        );
        clipped.environment(density, desen_frame::ShellKind::Web, desen_frame::Os::Ios);
        clipped.open();
        let root = bounds(&clipped.engine, clipped.engine.find(ROOT).unwrap());
        let right = (root.x + root.width) as f32;
        let (offset, hidden) = (0..=value.chars().count() as u32)
            .find_map(|offset| {
                let session = clipped.select(offset, offset);
                (session.caret.x > right && session.caret.x - right < 20.0).then_some((offset, session))
            })
            .expect("the authored scaled field has a caret just beyond its ancestor's clip");
        let point = Point { x: right - 1.0, y: caret_center(&hidden).y };
        let owner = clipped.engine.find(&format!("{ROOT}/field")).unwrap();
        let owner_bounds = bounds(&clipped.engine, owner);
        assert!(
            f64::from(point.x) > owner_bounds.x && f64::from(point.x) < owner_bounds.x + owner_bounds.width
        );
        assert!(hidden.caret.x - point.x < 22.0, "the visible finger is near the entirely clipped caret");
        clipped.finger(PointerPhase::Down, 8, point);
        assert_eq!(
            clipped.engine.input.capture_target(),
            Some(owner),
            "normal hit-testing reaches the visible owner"
        );
        clipped.finger(PointerPhase::Move, 8, Point { x: point.x - 40.0, y: point.y });
        assert_ne!(
            clipped.engine.input.claim(),
            Some(TextSelection),
            "an invisible caret cannot start a drag through its ancestor's clip"
        );
        clipped.finger(PointerPhase::Cancel, 8, point);
        assert_eq!(clipped.range(), TextRange { start: offset, end: offset });
        assert_eq!(clipped.count("value"), Some(text(value)));
    }
}
