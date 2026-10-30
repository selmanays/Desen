//! UIKit's touches as the core's pointer inputs (09 §4.4). UIKit gives a
//! touch no number, only the same `UITouch` object from its begin to its
//! end; the shell gives each one a pointer id of its own for that time.
//! A later touch gets a new id (07 §17). The core recognizes pinch and
//! rotate from the raw contacts itself (06 §5.8), so two fingers are two
//! pointers, never a gesture input.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use desen_frame::{Modifiers, Point, PointerButton, PointerInput, PointerPhase, PointerType};

/// `UITouchPhase`, for the phases a touch handler is called with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Began,
    Moved,
    /// A touch that did not move while another did.
    Stationary,
    Ended,
    Cancelled,
}

impl Phase {
    /// The phase of a raw `UITouchPhase`; the hover phases of an indirect
    /// pointer (5–7) are no touch phase.
    pub fn from_raw(raw: isize) -> Option<Phase> {
        match raw {
            0 => Some(Phase::Began),
            1 => Some(Phase::Moved),
            2 => Some(Phase::Stationary),
            3 => Some(Phase::Ended),
            4 => Some(Phase::Cancelled),
            _ => None,
        }
    }
}

/// The pointer type of a raw `UITouchType`: a finger on the screen
/// (`direct`, 0) or through a remote (`indirect`, 1) is a touch, the
/// Pencil (2) a pen and a trackpad's or mouse's pointer (3) a mouse.
pub fn pointer_type(raw: isize) -> PointerType {
    match raw {
        2 => PointerType::Pen,
        3 => PointerType::Mouse,
        _ => PointerType::Touch,
    }
}

/// The buttons a raw `UIEventButtonMask` (iOS 13.4) holds: primary is
/// 1 << 0, secondary 1 << 1.
pub fn buttons(mask: isize) -> Vec<PointerButton> {
    let mut buttons = Vec::new();
    if mask & 1 != 0 {
        buttons.push(PointerButton::Primary);
    }
    if mask & (1 << 1) != 0 {
        buttons.push(PointerButton::Secondary);
    }
    buttons
}

/// `UIKeyModifierFlags` (iOS 13.4): the keys a hardware keyboard holds
/// down while the screen is touched.
pub fn modifiers(flags: isize) -> Modifiers {
    Modifiers {
        shift: flags & (1 << 17) != 0,
        ctrl: flags & (1 << 18) != 0,
        alt: flags & (1 << 19) != 0,
        cmd: flags & (1 << 20) != 0,
    }
}

/// What the shell reads from one `UITouch`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchFields {
    /// The touch object's address: the same for one touch from its begin
    /// to its end, and only then.
    pub touch: usize,
    pub phase: Phase,
    pub kind: PointerType,
    /// `locationInView:`, in points: logical px.
    pub position: Point,
    /// `force` and `maximumPossibleForce`; a screen without force sensing
    /// reports 0 for both.
    pub force: f64,
    pub max_force: f64,
    /// The event's `buttonMask`: what a mouse or trackpad holds down. A
    /// finger and the Pencil press as the primary button.
    pub button_mask: isize,
    pub modifiers: Modifiers,
}

impl TouchFields {
    /// The buttons held now.
    fn held(&self) -> Vec<PointerButton> {
        match self.kind {
            PointerType::Mouse => buttons(self.button_mask),
            PointerType::Touch | PointerType::Pen => vec![PointerButton::Primary],
        }
    }

    /// The force as 0..1, 0 where the screen has none (as a mouse event
    /// without pressure is).
    fn pressure(&self) -> f32 {
        if self.max_force > 0.0 && self.force.is_finite() {
            (self.force / self.max_force).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }
}

/// The touches on the screen: each one's pointer id and the button it
/// pressed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TouchTracker {
    next: u64,
    down: BTreeMap<usize, (u64, PointerButton)>,
}

impl Default for TouchTracker {
    fn default() -> Self {
        TouchTracker::new()
    }
}

impl TouchTracker {
    pub fn new() -> TouchTracker {
        TouchTracker { next: 1, down: BTreeMap::new() }
    }

    /// The actual sole contact, for native gestures with no public touch id.
    /// Ambiguous multi-contact native sessions cannot borrow another source.
    #[cfg(target_os = "ios")]
    pub(crate) fn sole_pointer(&self) -> Option<u64> {
        (self.down.len() == 1).then(|| self.down.values().next().map(|(id, _)| *id)).flatten()
    }

    /// The pointer input for one touch's phase: `down` on its begin,
    /// `move` while it moves, `up` or `cancel` at its end. A touch that did
    /// not move, or one whose begin the view never saw, sends nothing.
    pub fn input(&mut self, fields: TouchFields) -> Option<PointerInput> {
        let (kind, pointer, button, buttons) = match fields.phase {
            Phase::Began => {
                // A begin for a touch still down is UIKit's reuse of a
                // freed object: the old touch ended unseen. A mouse's
                // touch begins with the button its press holds.
                let held = fields.held();
                let button = held.first().copied().unwrap_or(PointerButton::Primary);
                let id = self.next;
                self.next += 1;
                self.down.insert(fields.touch, (id, button));
                (PointerPhase::Down, id, Some(button), if held.is_empty() { vec![button] } else { held })
            }
            Phase::Moved => {
                let (id, button) = *self.down.get(&fields.touch)?;
                let held = fields.held();
                (PointerPhase::Move, id, None, if held.is_empty() { vec![button] } else { held })
            }
            Phase::Stationary => return None,
            Phase::Ended => {
                let (id, button) = self.down.remove(&fields.touch)?;
                let held = fields.held().into_iter().filter(|b| *b != button).collect();
                let held = if fields.kind == PointerType::Mouse { held } else { Vec::new() };
                (PointerPhase::Up, id, Some(button), held)
            }
            Phase::Cancelled => {
                let (id, _) = self.down.remove(&fields.touch)?;
                (PointerPhase::Cancel, id, None, Vec::new())
            }
        };
        Some(PointerInput {
            kind,
            pointer,
            pointer_type: fields.kind,
            button,
            buttons,
            position: fields.position,
            pressure: fields.pressure(),
            modifiers: fields.modifiers,
        })
    }

    /// How many touches are down.
    pub fn count(&self) -> usize {
        self.down.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(touch: usize, phase: Phase, x: f32) -> TouchFields {
        TouchFields {
            touch,
            phase,
            kind: PointerType::Touch,
            position: Point { x, y: 10.0 },
            force: 0.0,
            max_force: 0.0,
            button_mask: 0,
            modifiers: Modifiers::default(),
        }
    }

    #[test]
    fn a_touch_keeps_one_id_from_begin_to_end() {
        let mut tracker = TouchTracker::new();
        let down = tracker.input(touch(0xa0, Phase::Began, 1.0)).unwrap();
        assert_eq!((down.kind, down.pointer, down.pointer_type), (PointerPhase::Down, 1, PointerType::Touch));
        assert_eq!(
            (down.button, down.buttons.as_slice()),
            (Some(PointerButton::Primary), &[PointerButton::Primary][..])
        );
        let moved = tracker.input(touch(0xa0, Phase::Moved, 5.0)).unwrap();
        assert_eq!((moved.kind, moved.pointer, moved.button), (PointerPhase::Move, 1, None));
        assert_eq!(moved.position, Point { x: 5.0, y: 10.0 });
        assert_eq!(tracker.input(touch(0xa0, Phase::Stationary, 5.0)), None);
        let up = tracker.input(touch(0xa0, Phase::Ended, 5.0)).unwrap();
        assert_eq!((up.kind, up.pointer, up.buttons.len()), (PointerPhase::Up, 1, 0));
        assert_eq!(tracker.count(), 0);
        assert_eq!(tracker.input(touch(0xa0, Phase::Moved, 6.0)), None, "the touch ended");
        let again = tracker.input(touch(0xa0, Phase::Began, 1.0)).unwrap();
        assert_eq!(again.pointer, 2, "a later touch on a reused object is a new pointer");
    }

    #[test]
    fn two_fingers_are_two_pointers() {
        let mut tracker = TouchTracker::new();
        let a = tracker.input(touch(0xa0, Phase::Began, 1.0)).unwrap();
        let b = tracker.input(touch(0xb0, Phase::Began, 9.0)).unwrap();
        assert_ne!(a.pointer, b.pointer);
        assert_eq!(tracker.count(), 2);
        let cancel = tracker.input(touch(0xb0, Phase::Cancelled, 9.0)).unwrap();
        assert_eq!((cancel.kind, cancel.pointer, cancel.button), (PointerPhase::Cancel, b.pointer, None));
        assert_eq!(tracker.input(touch(0xa0, Phase::Moved, 2.0)).unwrap().pointer, a.pointer);
    }

    #[test]
    fn force_is_pressure_where_the_screen_has_it() {
        let mut tracker = TouchTracker::new();
        let flat = tracker.input(touch(1, Phase::Began, 0.0)).unwrap();
        assert_eq!(flat.pressure, 0.0);
        let pressed =
            tracker.input(TouchFields { force: 1.5, max_force: 6.0, ..touch(2, Phase::Began, 0.0) }).unwrap();
        assert_eq!(pressed.pressure, 0.25);
        let over =
            tracker.input(TouchFields { force: 9.0, max_force: 6.0, ..touch(3, Phase::Began, 0.0) }).unwrap();
        assert_eq!(over.pressure, 1.0);
    }

    #[test]
    fn a_mouse_presses_with_the_button_it_holds() {
        let mut tracker = TouchTracker::new();
        let mouse = |phase, mask| TouchFields {
            kind: PointerType::Mouse,
            button_mask: mask,
            ..touch(0xc0, phase, 3.0)
        };
        let down = tracker.input(mouse(Phase::Began, 1 << 1)).unwrap();
        assert_eq!(
            (down.button, down.buttons.as_slice()),
            (Some(PointerButton::Secondary), &[PointerButton::Secondary][..])
        );
        let moved = tracker.input(mouse(Phase::Moved, 1 << 1)).unwrap();
        assert_eq!(moved.buttons, [PointerButton::Secondary]);
        let up = tracker.input(mouse(Phase::Ended, 1 << 1)).unwrap();
        assert_eq!(
            (up.button, up.buttons.len()),
            (Some(PointerButton::Secondary), 0),
            "a right click is no primary press"
        );
        let primary = tracker.input(mouse(Phase::Began, 1)).unwrap();
        assert_eq!(primary.button, Some(PointerButton::Primary));
        let finger =
            tracker.input(TouchFields { button_mask: 1 << 1, ..touch(0xd0, Phase::Began, 1.0) }).unwrap();
        assert_eq!(finger.button, Some(PointerButton::Primary), "a finger presses as the primary button");
    }

    #[test]
    fn raw_values_map_as_uikit_defines_them() {
        assert_eq!(Phase::from_raw(0), Some(Phase::Began));
        assert_eq!(Phase::from_raw(4), Some(Phase::Cancelled));
        assert_eq!(Phase::from_raw(5), None, "a hover phase is no touch phase");
        assert_eq!(pointer_type(0), PointerType::Touch);
        assert_eq!(pointer_type(2), PointerType::Pen);
        assert_eq!(pointer_type(3), PointerType::Mouse);
        assert_eq!(buttons(0b11), [PointerButton::Primary, PointerButton::Secondary]);
        assert_eq!(buttons(0), []);
        let held = modifiers((1 << 17) | (1 << 20) | (1 << 16));
        assert_eq!(held, Modifiers { shift: true, ctrl: false, alt: false, cmd: true });
    }
}
