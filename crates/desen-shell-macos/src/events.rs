//! AppKit events as the core's inputs (09 §4.4). The platform copies the
//! fields it needs out of each `NSEvent`; everything here is plain data,
//! so the translation is tested with recorded field values.
//!
//! Positions are the view's points with a top-left origin (the view is
//! flipped), which are logical window px.

#![forbid(unsafe_code)]

use desen_frame::{
    GestureInput, GestureKind, GesturePhase, Modifiers, Point, PointerButton, PointerInput, PointerPhase,
    PointerType, WheelInput, WheelSource, WheelUnit,
};

/// `NSEventModifierFlags` bits.
pub const FLAG_SHIFT: u64 = 1 << 17;
pub const FLAG_CONTROL: u64 = 1 << 18;
pub const FLAG_OPTION: u64 = 1 << 19;
pub const FLAG_COMMAND: u64 = 1 << 20;

/// `NSEventPhase` bits.
pub const PHASE_BEGAN: u64 = 1;
pub const PHASE_STATIONARY: u64 = 2;
pub const PHASE_CHANGED: u64 = 4;
pub const PHASE_ENDED: u64 = 8;
pub const PHASE_CANCELLED: u64 = 16;
pub const PHASE_MAY_BEGIN: u64 = 32;

/// The platform pointer id of the mouse (09 §4.4): a Mac has one.
pub const MOUSE_POINTER: u64 = 1;

/// `NSEventType`s of the keyboard.
pub const EVENT_KEY_DOWN: usize = 10;
pub const EVENT_KEY_UP: usize = 11;
pub const EVENT_FLAGS_CHANGED: usize = 12;

/// A key release with Command held. `-[NSApplication sendEvent:]` drops
/// these, so a key pressed with Command would never be released; the
/// shell's application hands them to their window itself.
pub fn is_command_key_up(event_type: usize, flags: u64) -> bool {
    event_type == EVENT_KEY_UP && flags & FLAG_COMMAND != 0
}

/// Shift, Control, Option and Command (09 §4.4 item 2).
pub fn modifiers(flags: u64) -> Modifiers {
    Modifiers {
        shift: flags & FLAG_SHIFT != 0,
        ctrl: flags & FLAG_CONTROL != 0,
        alt: flags & FLAG_OPTION != 0,
        cmd: flags & FLAG_COMMAND != 0,
    }
}

/// `buttonNumber`: 0 left, 1 right, 2 middle, 3 and 4 the side buttons.
pub fn button(number: i64) -> Option<PointerButton> {
    match number {
        0 => Some(PointerButton::Primary),
        1 => Some(PointerButton::Secondary),
        2 => Some(PointerButton::Middle),
        3 => Some(PointerButton::Back),
        4 => Some(PointerButton::Forward),
        _ => None,
    }
}

/// Which family of mouse handlers an event came to: the handler names
/// the button of the left and right buttons, whatever `buttonNumber` a
/// made-up event carries; the other buttons have their number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonHandler {
    /// `mouseDown:`, `mouseUp:`.
    Left,
    /// `rightMouseDown:`, `rightMouseUp:`.
    Right,
    /// `otherMouseDown:`, `otherMouseUp:`, and the moves.
    Other,
}

impl ButtonHandler {
    /// The `buttonNumber` of the event.
    pub fn button(self, reported: i64) -> i64 {
        match self {
            ButtonHandler::Left => 0,
            ButtonHandler::Right => 1,
            ButtonHandler::Other => reported,
        }
    }
}

/// The mouse event handlers of the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseKind {
    /// `mouseDown:`, `rightMouseDown:`, `otherMouseDown:`.
    Down,
    Up,
    /// `…MouseDragged:`: a move with a button held.
    Dragged,
    Moved,
    Entered,
    Exited,
}

/// The fields of one mouse event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouseFields {
    pub kind: MouseKind,
    /// `buttonNumber`; read for downs and ups only.
    pub button: i64,
    pub position: Point,
    /// The position is inside the view's bounds.
    pub inside: bool,
    pub modifier_flags: u64,
    /// `pressure`, 0 where the event has none.
    pub pressure: f32,
    /// A tablet pen (`subtype` tablet point).
    pub pen: bool,
}

/// The buttons held and whether the pointer is over the view.
///
/// - A press captures the pointer: while a button is held the drag goes on
///   outside the view and no `leave` is sent; the `leave` follows the last
///   release when it happens outside.
/// - A release whose press never arrived (the click that made the window
///   key does not reach the view) is dropped.
/// - Losing key-window status with buttons held cancels them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PointerTracker {
    held: Vec<PointerButton>,
    /// Where the last mouse event was.
    last: Point,
}

impl PointerTracker {
    pub fn new() -> Self {
        PointerTracker { held: Vec::new(), last: Point { x: 0.0, y: 0.0 } }
    }

    /// The buttons held, in press order.
    pub fn held(&self) -> &[PointerButton] {
        &self.held
    }

    /// The inputs one mouse event makes.
    pub fn mouse(&mut self, e: &MouseFields) -> Vec<PointerInput> {
        let input = |kind, button, held: &[PointerButton]| PointerInput {
            kind,
            pointer: MOUSE_POINTER,
            pointer_type: if e.pen { PointerType::Pen } else { PointerType::Mouse },
            button,
            buttons: held.to_vec(),
            position: e.position,
            pressure: e.pressure,
            modifiers: modifiers(e.modifier_flags),
        };
        self.last = e.position;
        match e.kind {
            MouseKind::Down => {
                let Some(b) = button(e.button).filter(|b| !self.held.contains(b)) else { return Vec::new() };
                self.held.push(b);
                vec![input(PointerPhase::Down, Some(b), &self.held)]
            }
            MouseKind::Up => {
                let Some(b) = button(e.button) else { return Vec::new() };
                let Some(at) = self.held.iter().position(|&h| h == b) else { return Vec::new() };
                self.held.remove(at);
                let mut out = vec![input(PointerPhase::Up, Some(b), &self.held)];
                if self.held.is_empty() && !e.inside {
                    out.push(input(PointerPhase::Leave, None, &[]));
                }
                out
            }
            MouseKind::Dragged | MouseKind::Moved => vec![input(PointerPhase::Move, None, &self.held)],
            // Entering shows where the pointer is at once; while a button
            // is held the drag's moves already do.
            MouseKind::Entered if self.held.is_empty() => vec![input(PointerPhase::Move, None, &[])],
            MouseKind::Exited if self.held.is_empty() => vec![input(PointerPhase::Leave, None, &[])],
            MouseKind::Entered | MouseKind::Exited => Vec::new(),
        }
    }

    /// The window stopped being key: a held press is cancelled where the
    /// pointer was last seen.
    pub fn resign_key(&mut self) -> Option<PointerInput> {
        if self.held.is_empty() {
            return None;
        }
        self.held.clear();
        Some(PointerInput {
            kind: PointerPhase::Cancel,
            pointer: MOUSE_POINTER,
            pointer_type: PointerType::Mouse,
            button: None,
            buttons: Vec::new(),
            position: self.last,
            pressure: 0.0,
            modifiers: Modifiers::default(),
        })
    }
}

/// The fields of one `scrollWheel:` event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollFields {
    pub position: Point,
    /// `scrollingDeltaX`, `scrollingDeltaY`: positive when the content
    /// moves right or down.
    pub delta: (f64, f64),
    /// `hasPreciseScrollingDeltas`: px; else lines.
    pub precise: bool,
    pub phase: u64,
    pub momentum_phase: u64,
    pub modifier_flags: u64,
}

/// Scroll events as wheel inputs (09 §4.4 item 3):
/// - `delta` is positive toward the end of the content, so it is minus
///   AppKit's scrolling delta;
/// - a trackpad (an event with a phase or a momentum phase) reports its
///   gesture phases: began, changed, ended and cancelled become
///   `begin`, `change`, `end` and `cancel`; may-begin and stationary carry nothing;
///   an `end` without movement is still sent, it ends the sequence;
/// - an `end` that ends nothing is dropped: fingers resting on the
///   trackpad send may-begin, then cancelled, and never began;
/// - inertia arrives as momentum events: `momentum` with no phase; those
///   without movement are dropped;
/// - a mouse wheel without movement is dropped.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WheelTracker {
    /// A trackpad gesture began (or changed) and has not ended.
    open: bool,
}

impl WheelTracker {
    pub fn new() -> Self {
        WheelTracker { open: false }
    }

    /// The input one scroll event makes, or `None` for one that carries
    /// nothing.
    pub fn wheel(&mut self, e: &ScrollFields) -> Option<WheelInput> {
        let input = wheel(e)?;
        match input.phase {
            Some(GesturePhase::Begin | GesturePhase::Change) => self.open = true,
            Some(GesturePhase::Cancel) if e.momentum_phase == PHASE_CANCELLED => self.open = false,
            Some(GesturePhase::End | GesturePhase::Cancel) if !std::mem::take(&mut self.open) => return None,
            Some(GesturePhase::End | GesturePhase::Cancel) | None => {}
        }
        Some(input)
    }
}

/// One scroll event's input, before the gesture's state is known.
fn wheel(e: &ScrollFields) -> Option<WheelInput> {
    let delta = Point { x: -e.delta.0 as f32, y: -e.delta.1 as f32 };
    let still = delta.x == 0.0 && delta.y == 0.0;
    let trackpad = e.phase != 0 || e.momentum_phase != 0;
    let cancelled_momentum = e.momentum_phase == PHASE_CANCELLED;
    let momentum = e.momentum_phase != 0 && !cancelled_momentum;
    let phase = if cancelled_momentum {
        Some(GesturePhase::Cancel)
    } else if momentum || e.phase == 0 {
        None
    } else {
        Some(gesture_phase(e.phase)?)
    };
    if still && (momentum || !trackpad) {
        return None;
    }
    Some(WheelInput {
        position: e.position,
        delta,
        unit: if e.precise { WheelUnit::Px } else { WheelUnit::Line },
        modifiers: modifiers(e.modifier_flags),
        source: if trackpad { WheelSource::Trackpad } else { WheelSource::Mouse },
        phase,
        momentum,
    })
}

/// A gesture phase, or `None` for may-begin, stationary and unknown bits.
fn gesture_phase(phase: u64) -> Option<GesturePhase> {
    match phase {
        PHASE_BEGAN => Some(GesturePhase::Begin),
        PHASE_CHANGED => Some(GesturePhase::Change),
        PHASE_ENDED => Some(GesturePhase::End),
        PHASE_CANCELLED => Some(GesturePhase::Cancel),
        PHASE_STATIONARY | PHASE_MAY_BEGIN => None,
        _ => None,
    }
}

/// The fields of one `magnifyWithEvent:` event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagnifyFields {
    pub position: Point,
    /// `magnification`: the change since the last event, as a fraction.
    pub magnification: f64,
    pub phase: u64,
}

/// A trackpad pinch as `gesture` inputs (09 §4.4 item 4). `scale`
/// accumulates since the begin and is 1 there: each event multiplies it by
/// `1 + magnification`. The begin's own magnification counts from the next
/// input on. Cancellation keeps the last scale and drops its unused delta.
/// A change or terminal event without a begin is dropped; a factor that is
/// not positive (a magnification of −1 or less) is ignored.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MagnifyTracker {
    scale: Option<f64>,
}

impl MagnifyTracker {
    pub fn new() -> Self {
        MagnifyTracker { scale: None }
    }

    pub fn magnify(&mut self, e: &MagnifyFields) -> Option<GestureInput> {
        let phase = gesture_phase(e.phase)?;
        let factor = Some(1.0 + e.magnification).filter(|f| f.is_finite() && *f > 0.0).unwrap_or(1.0);
        let reported = match phase {
            GesturePhase::Begin => {
                self.scale = Some(factor);
                1.0
            }
            GesturePhase::Cancel => self.scale.take()?,
            GesturePhase::Change | GesturePhase::End => {
                let scale = self.scale? * factor;
                self.scale = (phase == GesturePhase::Change).then_some(scale);
                scale
            }
        };
        Some(GestureInput {
            kind: GestureKind::Pinch,
            phase,
            scale: reported as f32,
            angle: 0.0,
            position: e.position,
        })
    }
}

/// Actual AppKit-recognized swipe event fields. NSEvent.h defines positive X
/// as left and positive Y as up. The unitless signs are directions, never
/// substitute screen distances or velocities for raw touch SWIPE thresholds.
#[derive(Debug, Clone, Copy)]
pub struct SwipeFields {
    pub position: Point,
    pub delta: (f64, f64),
}

pub fn swipe(fields: &SwipeFields) -> Option<desen_frame::SwipeInput> {
    let (x, y) = fields.delta;
    if !x.is_finite()
        || !y.is_finite()
        || !fields.position.x.is_finite()
        || !fields.position.y.is_finite()
        || x == 0.0 && y == 0.0
    {
        return None;
    }
    let direction = if x.abs() >= y.abs() {
        if x > 0.0 { desen_frame::SwipeDirection::Left } else { desen_frame::SwipeDirection::Right }
    } else if y > 0.0 {
        desen_frame::SwipeDirection::Up
    } else {
        desen_frame::SwipeDirection::Down
    };
    Some(desen_frame::SwipeInput { position: fields.position, direction })
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Point = Point { x: 10.0, y: 20.0 };

    fn mouse(kind: MouseKind, button: i64, inside: bool) -> MouseFields {
        MouseFields { kind, button, position: AT, inside, modifier_flags: 0, pressure: 1.0, pen: false }
    }

    fn summary(inputs: &[PointerInput]) -> Vec<(PointerPhase, Option<PointerButton>, Vec<PointerButton>)> {
        inputs.iter().map(|i| (i.kind, i.button, i.buttons.clone())).collect()
    }

    use MouseKind::*;
    use PointerButton::{Back, Forward, Middle, Primary, Secondary};
    use PointerPhase as P;

    #[test]
    fn the_handler_names_the_left_and_right_buttons() {
        assert_eq!(ButtonHandler::Left.button(1), 0);
        assert_eq!(ButtonHandler::Right.button(0), 1, "a made-up right press reports 0");
        assert_eq!(ButtonHandler::Other.button(3), 3);
        assert_eq!(button(ButtonHandler::Right.button(0)), Some(Secondary));
    }

    #[test]
    fn button_numbers() {
        let names: Vec<_> = (0..6).map(button).collect();
        assert_eq!(names, [Some(Primary), Some(Secondary), Some(Middle), Some(Back), Some(Forward), None]);
        assert_eq!(button(-1), None);
    }

    #[test]
    fn command_key_releases_are_delivered_by_the_shell() {
        assert!(is_command_key_up(EVENT_KEY_UP, FLAG_COMMAND));
        assert!(is_command_key_up(EVENT_KEY_UP, FLAG_COMMAND | FLAG_SHIFT));
        assert!(!is_command_key_up(EVENT_KEY_UP, FLAG_SHIFT), "AppKit delivers these itself");
        assert!(!is_command_key_up(EVENT_KEY_DOWN, FLAG_COMMAND));
        assert!(!is_command_key_up(EVENT_FLAGS_CHANGED, FLAG_COMMAND));
    }

    #[test]
    fn modifier_flags() {
        assert_eq!(modifiers(0), Modifiers::default());
        let all = modifiers(FLAG_SHIFT | FLAG_CONTROL | FLAG_OPTION | FLAG_COMMAND | 1 << 16 | 1 << 23);
        assert_eq!(all, Modifiers { shift: true, alt: true, ctrl: true, cmd: true });
        assert_eq!(modifiers(FLAG_OPTION), Modifiers { alt: true, ..Modifiers::default() });
        assert_eq!(
            modifiers(FLAG_COMMAND | FLAG_SHIFT),
            Modifiers { shift: true, cmd: true, ..Modifiers::default() }
        );
    }

    #[test]
    fn press_drag_release() {
        let mut t = PointerTracker::new();
        let mut out = t.mouse(&mouse(Down, 0, true));
        out.extend(t.mouse(&mouse(Dragged, 0, true)));
        out.extend(t.mouse(&mouse(Down, 1, true)));
        out.extend(t.mouse(&mouse(Up, 0, true)));
        out.extend(t.mouse(&mouse(Up, 1, true)));
        out.extend(t.mouse(&mouse(Moved, 0, true)));
        assert_eq!(
            summary(&out),
            [
                (P::Down, Some(Primary), vec![Primary]),
                (P::Move, None, vec![Primary]),
                (P::Down, Some(Secondary), vec![Primary, Secondary]),
                (P::Up, Some(Primary), vec![Secondary]),
                (P::Up, Some(Secondary), vec![]),
                (P::Move, None, vec![]),
            ]
        );
        assert!(out.iter().all(|i| i.pointer == MOUSE_POINTER && i.position == AT));
        assert_eq!(out[0].pointer_type, PointerType::Mouse);
        assert_eq!(out[0].pressure, 1.0);
    }

    #[test]
    fn a_press_captures_until_its_release_outside() {
        let mut t = PointerTracker::new();
        t.mouse(&mouse(Down, 0, true));
        assert!(t.mouse(&mouse(Exited, 0, false)).is_empty(), "no leave while a button is held");
        assert_eq!(summary(&t.mouse(&mouse(Dragged, 0, false))), [(P::Move, None, vec![Primary])]);
        assert!(t.mouse(&mouse(Entered, 0, true)).is_empty());
        assert!(t.mouse(&mouse(Exited, 0, false)).is_empty());
        assert_eq!(
            summary(&t.mouse(&mouse(Up, 0, false))),
            [(P::Up, Some(Primary), vec![]), (P::Leave, None, vec![])],
            "the leave follows the release outside"
        );
        assert_eq!(summary(&t.mouse(&mouse(Entered, 0, true))), [(P::Move, None, vec![])]);
        assert_eq!(summary(&t.mouse(&mouse(Exited, 0, false))), [(P::Leave, None, vec![])]);
        // A release inside sends no leave.
        t.mouse(&mouse(Down, 2, true));
        assert_eq!(summary(&t.mouse(&mouse(Up, 2, true))), [(P::Up, Some(Middle), vec![])]);
    }

    #[test]
    fn a_release_without_its_press_is_dropped() {
        let mut t = PointerTracker::new();
        assert!(t.mouse(&mouse(Up, 0, true)).is_empty());
        assert!(t.mouse(&mouse(Down, 7, true)).is_empty(), "a button the core has no name for");
        assert!(t.mouse(&mouse(Up, 7, true)).is_empty());
        t.mouse(&mouse(Down, 0, true));
        assert!(t.mouse(&mouse(Down, 0, true)).is_empty(), "a second press of a held button");
        assert!(t.mouse(&mouse(Up, 1, true)).is_empty());
        assert_eq!(t.held(), [Primary]);
    }

    #[test]
    fn losing_key_status_cancels_held_buttons() {
        let mut t = PointerTracker::new();
        assert_eq!(t.resign_key(), None);
        t.mouse(&mouse(Down, 0, true));
        t.mouse(&mouse(Down, 1, true));
        let cancel = t.resign_key().unwrap();
        assert_eq!((cancel.kind, cancel.button, cancel.buttons.clone()), (P::Cancel, None, vec![]));
        assert_eq!(cancel.position, AT, "where the pointer was last seen");
        assert!(t.held().is_empty());
        assert!(t.mouse(&mouse(Up, 0, true)).is_empty(), "its release has no press any more");
    }

    #[test]
    fn a_pen_and_modifiers_ride_along() {
        let mut t = PointerTracker::new();
        let mut e = mouse(Down, 0, true);
        e.pen = true;
        e.pressure = 0.25;
        e.modifier_flags = FLAG_SHIFT | FLAG_COMMAND;
        let down = &t.mouse(&e)[0];
        assert_eq!((down.pointer_type, down.pressure), (PointerType::Pen, 0.25));
        assert_eq!(down.modifiers, Modifiers { shift: true, cmd: true, ..Modifiers::default() });
    }

    fn scroll(dy: f64, precise: bool, phase: u64, momentum_phase: u64) -> ScrollFields {
        ScrollFields { position: AT, delta: (0.5, dy), precise, phase, momentum_phase, modifier_flags: 0 }
    }

    type WheelSummary = (f32, f32, WheelUnit, WheelSource, Option<GesturePhase>, bool);

    fn wheel_summary(t: &mut WheelTracker, e: &ScrollFields) -> Option<WheelSummary> {
        t.wheel(e).map(|w| (w.delta.x, w.delta.y, w.unit, w.source, w.phase, w.momentum))
    }

    #[test]
    fn a_mouse_wheel_scrolls_by_lines() {
        use WheelSource::Mouse;
        let mut t = WheelTracker::new();
        assert_eq!(
            wheel_summary(&mut t, &scroll(1.0, false, 0, 0)),
            Some((-0.5, -1.0, WheelUnit::Line, Mouse, None, false))
        );
        assert_eq!(
            wheel_summary(&mut t, &scroll(-3.0, true, 0, 0)),
            Some((-0.5, 3.0, WheelUnit::Px, Mouse, None, false))
        );
        let mut still = scroll(0.0, false, 0, 0);
        still.delta.0 = 0.0;
        assert_eq!(t.wheel(&still), None);
        let mut e = scroll(1.0, false, 0, 0);
        e.modifier_flags = FLAG_CONTROL;
        assert!(t.wheel(&e).unwrap().modifiers.ctrl);
        assert_eq!(t.wheel(&e).unwrap().position, AT);
    }

    fn still(phase: u64, momentum: u64) -> ScrollFields {
        let mut e = scroll(0.0, true, phase, momentum);
        e.delta.0 = 0.0;
        e
    }

    #[test]
    fn a_trackpad_reports_its_phases_and_momentum() {
        use GesturePhase::{Begin, Cancel, Change, End};
        use WheelSource::Trackpad;
        let px = WheelUnit::Px;
        // One gesture after another, in order.
        let mut t = WheelTracker::new();
        let cases = [
            (still(PHASE_MAY_BEGIN, 0), None),
            (scroll(-2.0, true, PHASE_BEGAN, 0), Some((-0.5, 2.0, px, Trackpad, Some(Begin), false))),
            (scroll(-4.0, true, PHASE_CHANGED, 0), Some((-0.5, 4.0, px, Trackpad, Some(Change), false))),
            (still(PHASE_STATIONARY, 0), None),
            (still(PHASE_ENDED, 0), Some((0.0, 0.0, px, Trackpad, Some(End), false))),
            (scroll(-3.0, true, PHASE_BEGAN, 0), Some((-0.5, 3.0, px, Trackpad, Some(Begin), false))),
            (scroll(-1.0, true, PHASE_CANCELLED, 0), Some((-0.5, 1.0, px, Trackpad, Some(Cancel), false))),
            (scroll(-8.0, true, 0, PHASE_BEGAN), Some((-0.5, 8.0, px, Trackpad, None, true))),
            (scroll(-6.0, true, 0, PHASE_CHANGED), Some((-0.5, 6.0, px, Trackpad, None, true))),
            (still(0, PHASE_CHANGED), None),
            (still(0, PHASE_ENDED), None),
            (still(PHASE_BEGAN, 0), Some((0.0, 0.0, px, Trackpad, Some(Begin), false))),
            (still(PHASE_ENDED, 0), Some((0.0, 0.0, px, Trackpad, Some(End), false))),
        ];
        for (e, expected) in cases {
            assert_eq!(wheel_summary(&mut t, &e), expected, "{e:?}");
        }
    }

    #[test]
    fn an_end_that_ends_nothing_is_dropped() {
        use GesturePhase::{Change, End};
        let phase = |t: &mut WheelTracker, e: &ScrollFields| t.wheel(e).map(|w| w.phase);
        let mut t = WheelTracker::new();
        // Fingers rest on the trackpad and lift: may-begin, then cancelled.
        assert_eq!(phase(&mut t, &still(PHASE_MAY_BEGIN, 0)), None);
        assert_eq!(phase(&mut t, &still(PHASE_CANCELLED, 0)), None);
        assert_eq!(phase(&mut t, &still(PHASE_ENDED, 0)), None);
        // A change without a begin starts a sequence in the core, so its
        // end is sent; a second end is not.
        assert_eq!(phase(&mut t, &scroll(-2.0, true, PHASE_CHANGED, 0)), Some(Some(Change)));
        assert_eq!(phase(&mut t, &still(PHASE_ENDED, 0)), Some(Some(End)));
        assert_eq!(phase(&mut t, &still(PHASE_CANCELLED, 0)), None);
        // Momentum and the mouse wheel neither open nor close a gesture.
        assert_eq!(phase(&mut t, &scroll(-8.0, true, 0, PHASE_BEGAN)), Some(None));
        assert_eq!(phase(&mut t, &scroll(1.0, false, 0, 0)), Some(None));
        assert_eq!(phase(&mut t, &still(PHASE_ENDED, 0)), None);
    }

    fn magnify(m: f64, phase: u64) -> MagnifyFields {
        MagnifyFields { position: AT, magnification: m, phase }
    }

    #[test]
    fn a_pinch_accumulates_its_scale_from_the_begin() {
        let mut t = MagnifyTracker::new();
        assert_eq!(t.magnify(&magnify(0.5, PHASE_CHANGED)), None, "no begin yet");
        assert_eq!(t.magnify(&magnify(0.5, PHASE_ENDED)), None);
        let seen: Vec<_> = [
            magnify(0.0, PHASE_MAY_BEGIN),
            magnify(0.0, PHASE_BEGAN),
            magnify(0.5, PHASE_CHANGED),
            magnify(0.0, PHASE_STATIONARY),
            magnify(1.0, PHASE_CHANGED),
            magnify(-0.5, PHASE_ENDED),
        ]
        .iter()
        .filter_map(|e| t.magnify(e).map(|g| (g.phase, g.scale)))
        .collect();
        use GesturePhase::{Begin, Cancel, Change, End};
        assert_eq!(seen, [(Begin, 1.0), (Change, 1.5), (Change, 3.0), (End, 1.5)]);
        assert_eq!(t.magnify(&magnify(0.5, PHASE_CHANGED)), None, "the end ended it");
        let begin = t.magnify(&magnify(0.25, PHASE_BEGAN)).unwrap();
        assert_eq!(
            (begin.kind, begin.scale, begin.angle, begin.position),
            (GestureKind::Pinch, 1.0, 0.0, AT)
        );
        assert_eq!(
            t.magnify(&magnify(0.0, PHASE_CHANGED)).map(|g| g.scale),
            Some(1.25),
            "the begin's own part"
        );
        assert_eq!(
            t.magnify(&magnify(-2.0, PHASE_CHANGED)).map(|g| g.scale),
            Some(1.25),
            "a factor ≤ 0 is ignored"
        );
        assert_eq!(
            t.magnify(&magnify(0.0, PHASE_CANCELLED)).map(|g| (g.phase, g.scale)),
            Some((Cancel, 1.25))
        );
    }
}

#[cfg(test)]
mod cancellation_regressions {
    use super::*;
    fn pinch(delta: f64, phase: u64) -> MagnifyFields {
        MagnifyFields { position: Point { x: 10.0, y: 20.0 }, magnification: delta, phase }
    }
    #[test]
    fn native_pinch_cancellation_is_not_a_successful_end_or_a_final_zoom_delta() {
        let mut tracker = MagnifyTracker::new();
        tracker.magnify(&pinch(0.0, PHASE_BEGAN)).unwrap();
        assert_eq!(tracker.magnify(&pinch(0.5, PHASE_CHANGED)).unwrap().scale, 1.5);
        let cancelled = tracker.magnify(&pinch(99.0, PHASE_CANCELLED)).unwrap();
        assert_eq!(
            cancelled.scale, 1.5,
            "the cancelled native event must not apply an unaccepted final delta"
        );
        assert_ne!(cancelled.phase, GesturePhase::End, "BASE flattens cancel into a successful end");
        assert!(tracker.magnify(&pinch(1.0, PHASE_CHANGED)).is_none());
    }
    #[test]
    fn native_wheel_cancellation_keeps_its_distinct_terminal_reason() {
        let mut tracker = WheelTracker::new();
        let event = |phase| ScrollFields {
            position: Point { x: 1.0, y: 2.0 },
            delta: (0.0, -5.0),
            precise: true,
            phase,
            momentum_phase: 0,
            modifier_flags: 0,
        };
        tracker.wheel(&event(PHASE_BEGAN)).unwrap();
        let cancelled = tracker.wheel(&event(PHASE_CANCELLED)).unwrap();
        assert_ne!(
            cancelled.phase,
            Some(GesturePhase::End),
            "BASE changes the actual cancelled phase to End"
        );
        assert!(cancelled.phase.is_some());
        assert!(tracker.wheel(&event(PHASE_ENDED)).is_none());
    }
    #[test]
    fn cancelled_native_momentum_does_not_remain_an_unphased_inertia_delta() {
        let mut tracker = WheelTracker::new();
        let cancelled = tracker
            .wheel(&ScrollFields {
                position: Point { x: 1.0, y: 2.0 },
                delta: (0.0, -5.0),
                precise: true,
                phase: 0,
                momentum_phase: PHASE_CANCELLED,
                modifier_flags: 0,
            })
            .unwrap();
        assert!(cancelled.phase.is_some(), "BASE loses momentum cancellation as phase:none");
        assert!(!cancelled.momentum);
    }
}

/// The actual fields of one AppKit rotateWithEvent: callback.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotateFields {
    pub position: Point,
    /// NSEvent.rotation is a relative counterclockwise delta in degrees.
    pub rotation: f64,
    pub phase: u64,
}

/// Accumulates the native event stream in the existing shell event owner.
/// Desen angles are clockwise and relative to the start, whose reported
/// angle is zero; the begin's own native delta is retained for the next event.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RotateTracker {
    angle: Option<f64>,
}
impl RotateTracker {
    pub fn new() -> Self {
        Self { angle: None }
    }
    pub fn rotate(&mut self, event: &RotateFields) -> Option<GestureInput> {
        let phase = gesture_phase(event.phase)?;
        let angle = match phase {
            GesturePhase::Begin => {
                self.angle = (event.rotation.is_finite() && (event.rotation as f32).is_finite())
                    .then_some(-event.rotation);
                self.angle?;
                0.0
            }
            GesturePhase::Cancel => self.angle.take()?,
            GesturePhase::Change | GesturePhase::End => {
                let previous = self.angle?;
                let next = previous - event.rotation;
                let angle = if next.is_finite() && (next as f32).is_finite() { next } else { previous };
                self.angle = (phase == GesturePhase::Change).then_some(angle);
                angle
            }
        };
        Some(GestureInput {
            kind: GestureKind::Rotate,
            phase,
            scale: 1.0,
            angle: angle as f32,
            position: event.position,
        })
    }
}

#[cfg(test)]
mod native_rotation_regressions {
    use super::*;
    fn event(rotation: f64, phase: u64) -> RotateFields {
        RotateFields { position: Point { x: 12.0, y: 24.0 }, rotation, phase }
    }
    #[test]
    fn native_rotation_accumulates_clockwise_angle_from_actual_deltas_and_keeps_begin_part() {
        let mut tracker = RotateTracker::new();
        let begin = tracker.rotate(&event(2.0, PHASE_BEGAN)).unwrap();
        assert_eq!((begin.kind, begin.phase, begin.angle), (GestureKind::Rotate, GesturePhase::Begin, 0.0));
        let changed = tracker.rotate(&event(3.0, PHASE_CHANGED)).unwrap();
        assert_eq!(changed.angle, -5.0);
        assert_eq!(tracker.rotate(&event(-1.0, PHASE_CHANGED)).unwrap().angle, -4.0);
        let ended = tracker.rotate(&event(0.5, PHASE_ENDED)).unwrap();
        assert_eq!((ended.phase, ended.angle, ended.position), (GesturePhase::End, -4.5, begin.position));
        assert!(tracker.rotate(&event(1.0, PHASE_CHANGED)).is_none());
    }
    #[test]
    fn native_rotation_cancel_keeps_accepted_angle_ignores_the_cancel_delta_and_releases() {
        let mut tracker = RotateTracker::new();
        assert!(tracker.rotate(&event(1.0, PHASE_CHANGED)).is_none());
        tracker.rotate(&event(0.0, PHASE_BEGAN)).unwrap();
        assert_eq!(tracker.rotate(&event(-15.0, PHASE_CHANGED)).unwrap().angle, 15.0);
        let cancelled = tracker.rotate(&event(99.0, PHASE_CANCELLED)).unwrap();
        assert_eq!((cancelled.phase, cancelled.angle), (GesturePhase::Cancel, 15.0));
        assert!(tracker.rotate(&event(0.0, PHASE_ENDED)).is_none());
        assert!(tracker.rotate(&event(0.0, PHASE_CANCELLED)).is_none());
    }
    #[test]
    fn native_rotation_ignores_nonmovement_phases_and_never_emits_nonfinite_angle() {
        let mut tracker = RotateTracker::new();
        assert!(tracker.rotate(&event(0.0, PHASE_MAY_BEGIN)).is_none());
        assert!(tracker.rotate(&event(f64::NAN, PHASE_BEGAN)).is_none());
        tracker.rotate(&event(0.0, PHASE_BEGAN)).unwrap();
        assert!(tracker.rotate(&event(100.0, PHASE_STATIONARY)).is_none());
        assert_eq!(tracker.rotate(&event(f64::INFINITY, PHASE_CHANGED)).unwrap().angle, 0.0);
        assert_eq!(tracker.rotate(&event(-5.0, PHASE_ENDED)).unwrap().angle, 5.0);
    }
}
