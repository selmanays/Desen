//! The primary-pointer gesture machine for mouse, pen and touch (spec 06
//! §5.1–§5.8, §5.11) and hover transitions (§4.13).
//!
//! The runtime hit-tests, dispatches and runs built-ins; the machine decides
//! targets, payloads, capture, SLOP, claims, cancellation and the follow-up
//! tasks. For each pointer input the runtime calls one method and performs
//! the returned `PointerStep`s in order. After dispatching a new sequence's
//! press it calls `press_dispatched` with whether a handler ran `prevent`.
//!
//! Positions and deltas are viewport space (logical window px).

use desen_frame::{Modifiers, Point, PointerButton, PointerInput, PointerPhase, PointerType};

use super::constants::{
    LONG_PRESS_MS, MULTI_TAP_TOUCH_VIEWPORT_PX, SLOP_MOUSE_SCREEN_PX, SLOP_TEXT_CARET_VIEWPORT_PX,
    SLOP_TOUCH_SCREEN_PX, effective_multi_click,
};

/// What the machine asks about things.
pub trait PointerTree {
    type Id: Copy + PartialEq;
    /// The logical parent within the package and layer.
    fn parent(&self, id: Self::Id) -> Option<Self::Id>;
    /// Whether the thing is mounted.
    fn mounted(&self, id: Self::Id) -> bool;
    /// Effective `existence.enabled`.
    fn enabled(&self, id: Self::Id) -> bool;
    /// Mounted, effectively visible, enabled and not exiting (06 §5.5).
    fn can_receive(&self, id: Self::Id) -> bool;
    /// What the thing offers to claim a drag (06 §5.6), already folded with
    /// its effective `manipulation.editable` (M1).
    fn claims(&self, id: Self::Id) -> ClaimOffer;
    /// The scroller a wheel scrolling toward `direction` from `from` would
    /// take; a touch scroll pan takes it (06 §5.6 item 2).
    fn touch_pan(&self, from: Self::Id, direction: Point) -> Option<Self::Id>;
}

/// The `scroll.pan.drag` entries of a scroller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PanDrag {
    pub primary: bool,
    pub middle: bool,
    pub space: bool,
}

impl PanDrag {
    fn is_empty(self) -> bool {
        !(self.primary || self.middle || self.space)
    }
}

/// The claims a thing offers, in the per-thing order of 06 §5.6 item 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ClaimOffer {
    /// `manipulation.movable.axis` is set.
    pub movable: bool,
    /// The axes the movable moves along, `(x, y)`: a touch claims a
    /// single-axis movable only along its axis (06 §5.6 item 2).
    pub movable_axes: (bool, bool),
    /// `manipulation.resizable.axis` is set and the subtree is editable.
    pub resizable: bool,
    /// `manipulation.draggable.effect` is set.
    pub draggable: bool,
    /// The thing is a child of a `manipulation.reorderable`.
    pub reorder_child: bool,
    /// Selectable text or a text input: a mouse or pen drag selects text.
    pub text_selection: bool,
    /// The thing is a scroller with these `scroll.pan.drag` entries.
    pub pan: PanDrag,
}

/// An interaction zone hit at press time (schema/03 M1, I3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zone {
    Resize,
    Rotate,
    /// A touch text-selection handle, claimed without another press or tap.
    TextSelection,
    /// A vertical touch caret: a short press is still an ordinary tap.
    TextCaret,
}

/// The hit-test result of a press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PressHit<I> {
    /// The hit target; `None` when nothing is hit.
    pub target: Option<I>,
    /// The target's interaction zone under the pointer.
    pub zone: Option<Zone>,
    /// The press is on a scrollbar of `target` (a scroller).
    pub scrollbar: bool,
}

impl<I> PressHit<I> {
    pub fn thing(target: Option<I>) -> Self {
        PressHit { target, zone: None, scrollbar: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClaimKind {
    Resize,
    Rotate,
    Move,
    Drag,
    Reorder,
    TextSelection,
    ScrollPan,
    /// A scrollbar thumb drag or track press (schema/03 S12).
    Scrollbar,
}

/// A gesture claim: `thing` owns the rest of the sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Claim<I> {
    pub kind: ClaimKind,
    pub thing: I,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerEventKind {
    Press,
    Release,
    Move,
    Click,
    /// `interaction.gesture.tap`: a touch contact that ended without a
    /// claim, right before its `click` (06 §5.8 item 2).
    Tap,
    /// `interaction.gesture.long-press`: a held touch within SLOP.
    LongPress,
}

/// A pointer event to dispatch, with its payload (schema/03 rows).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerEvent<I> {
    pub kind: PointerEventKind,
    pub target: I,
    /// The deepest hit thing under the pointer at the event, if any.
    pub over: Option<I>,
    pub position: Point,
    /// For `move`, since the previous dispatched move (the press for the
    /// first); for `release` and `click`, since the press.
    pub delta: Point,
    pub button: Option<PointerButton>,
    pub pointer_type: PointerType,
    pub pressure: f32,
    pub modifiers: Modifiers,
    pub count: u32,
    pub cancelled: bool,
    pub moved: bool,
}

/// A follow-up task (06 §4.9 item 6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FollowUp<I> {
    /// Dispatch `click`. If its target has unmounted meanwhile, use its
    /// nearest mounted ancestor. `builtins` is false when the press was
    /// prevented (no link activation, no deferred selection). When
    /// `double_click` is true and the click was dispatched, queue a
    /// `double-click` with the same payload as the click task's follow-up.
    Click { event: PointerEvent<I>, builtins: bool, double_click: bool },
    /// Dispatch `tap`; unless `builtins` is false (the press was
    /// prevented) or a handler prevents it, run the primary press built-ins
    /// at its target, which touch runs at the tap (06 §5.8 item 2).
    Tap { event: PointerEvent<I>, builtins: bool },
    /// Select the word when applicable, then dispatch `long-press` and its
    /// unprevented context follow-up (06 §5.8 item 3).
    LongPress { event: PointerEvent<I>, builtins: bool },
    /// Hit-test `position` again once the press task has settled and
    /// dispatch `context` to the deepest hit thing (06 §5.1 item 5).
    Context { position: Point, button: PointerButton, pointer_type: PointerType, modifiers: Modifiers },
    /// Dispatch `navigation.back` (06 §5.1 item 6).
    NavigationBack,
}

/// One instruction for the runtime, in order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerStep<I> {
    /// Dispatch now, in the current task.
    Dispatch(PointerEvent<I>),
    /// Run the primary press built-ins at `target` (the press was not
    /// prevented): focus (06 §7.4), caret placement and text selection
    /// start, item selection (M3).
    PressBuiltins { target: I },
    /// Queue a follow-up task.
    FollowUp(FollowUp<I>),
    /// A gesture claim starts (its own start event, cursor, `dragging`).
    ClaimStart(Claim<I>),
    /// The claimed gesture moved: `delta` since the previous step, `total`
    /// since the press.
    ClaimMove { claim: Claim<I>, position: Point, delta: Point, total: Point },
    /// The claimed gesture ends. `cancelled` by a press cancel or Escape:
    /// move, resize and rotate end `cancelled: true`, a drag ends
    /// `dropped: false`, a reorder reverts, a pan stops, a text selection
    /// stays (06 §5.6 item 7).
    ClaimEnd { claim: Claim<I>, cancelled: bool },
}

/// Why a press is cancelled without a physical release (06 §5.5 item 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelCause {
    /// The shell's pointer-cancel.
    Shell,
    /// The window lost system focus or the app was suspended.
    WindowBlur,
    /// The capture target unmounted, hid, became disabled or began exiting.
    CaptureLost,
    /// A second touch contact arrived while the first was down (06 §5.8
    /// item 4).
    SecondContact,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct LastPress {
    t: f64,
    position: Point,
    count: u32,
    pointer_type: PointerType,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PendingPress {
    button: PointerButton,
    starts_sequence: bool,
    position: Point,
    modifiers: Modifiers,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Sequence<I> {
    pointer: u64,
    pointer_type: PointerType,
    button: PointerButton,
    press_point: Point,
    press_at: f64,
    press_target: Option<I>,
    /// The capture target; `None` for a dropped sequence.
    capture: Option<I>,
    last_move_point: Point,
    last_hit: Option<I>,
    pressure: f32,
    last_claim_point: Point,
    count: u32,
    modifiers: Modifiers,
    zone: Option<Zone>,
    scrollbar: bool,
    prevented: bool,
    /// The press was claimed at once and dispatches nothing (06 §5.6 item 3).
    immediate: bool,
    /// The sequence crossed SLOP.
    moved: bool,
    /// The long-press timer fired; this contact cannot tap or click.
    long_pressed: bool,
    /// A touch drag or reorder lifted by its long-press timer.
    lifted: Option<Claim<I>>,
    claim: Option<Claim<I>>,
    reserved_drag: Option<I>,
    claim_ended: bool,
    /// Other buttons pressed during the sequence, as a bit set.
    extra_buttons: u8,
}

fn button_bit(button: PointerButton) -> u8 {
    match button {
        PointerButton::Primary => 1,
        PointerButton::Secondary => 2,
        PointerButton::Middle => 4,
        PointerButton::Back => 8,
        PointerButton::Forward => 16,
    }
}

fn sub(a: Point, b: Point) -> Point {
    Point { x: a.x - b.x, y: a.y - b.y }
}

fn distance_squared(a: Point, b: Point) -> f32 {
    let d = sub(a, b);
    d.x * d.x + d.y * d.y
}

/// The nearest common ancestor-or-self of `a` and `b`, or `None` when they
/// share no ancestor (different layers).
pub fn common_ancestor<T: PointerTree>(tree: &T, a: T::Id, b: T::Id) -> Option<T::Id> {
    let mut x = Some(a);
    while let Some(candidate) = x {
        let mut y = Some(b);
        while let Some(other) = y {
            if other == candidate {
                return Some(candidate);
            }
            y = tree.parent(other);
        }
        x = tree.parent(candidate);
    }
    None
}

fn nearest<T: PointerTree>(tree: &T, from: T::Id, accept: impl Fn(T::Id) -> bool) -> Option<T::Id> {
    let mut at = Some(from);
    while let Some(id) = at {
        if accept(id) {
            return Some(id);
        }
        at = tree.parent(id);
    }
    None
}

/// The pointer gesture machine: mouse, pen and a touch sequence's first
/// contact.
#[derive(Debug, Clone, PartialEq)]
pub struct PointerMachine<I> {
    density: f32,
    multi_click: Option<f64>,
    sequence: Option<Sequence<I>>,
    last_press: Option<LastPress>,
    last_hover_point: Option<Point>,
    position: Option<Point>,
    /// The press awaiting `press_dispatched`.
    pending_press: Option<PendingPress>,
    /// The touch contacts down, in the order they began.
    touches: Vec<u64>,
}

impl<I: Copy + PartialEq> PointerMachine<I> {
    /// `density` is device px per logical px; `multi_click` the platform
    /// setting of 07 §17 item 4.
    pub fn new(density: f64, multi_click: Option<f64>) -> Self {
        let mut machine = PointerMachine {
            density: 1.0,
            multi_click,
            sequence: None,
            last_press: None,
            last_hover_point: None,
            position: None,
            pending_press: None,
            touches: Vec::new(),
        };
        machine.set_density(density);
        machine
    }

    /// An environment change of `density`.
    pub fn set_density(&mut self, density: f64) {
        self.density = if density.is_finite() && density > 0.0 { density as f32 } else { 1.0 };
    }

    /// An environment change of the `multi-click` setting.
    pub fn set_multi_click(&mut self, multi_click: Option<f64>) {
        self.multi_click = multi_click;
    }

    /// The `interaction.pointer.position` readout in viewport space.
    pub fn position(&self) -> Option<Point> {
        self.position
    }

    /// The capture target, for `captured` and `pressed` (schema/03).
    pub fn capture_target(&self) -> Option<I> {
        self.sequence.as_ref().and_then(|s| {
            if s.immediate && s.claim.is_none_or(|c| c.kind != ClaimKind::TextSelection) {
                None
            } else {
                s.capture
            }
        })
    }

    /// The running claimed gesture, if any.
    pub fn active_claim(&self) -> Option<Claim<I>> {
        self.sequence.as_ref().filter(|s| !s.claim_ended).and_then(|s| s.claim)
    }

    /// The pointer that owns the running sequence.
    pub fn sequence_pointer(&self) -> Option<u64> {
        self.sequence.as_ref().map(|s| s.pointer)
    }

    /// The button that started the running sequence.
    pub fn sequence_button(&self) -> Option<PointerButton> {
        self.sequence.as_ref().map(|s| s.button)
    }

    /// Admission metadata for this actual dispatched primary press. It does
    /// not cross SLOP, fire a timer, capture payload, or start a gesture.
    pub fn native_drag_ready<T: PointerTree<Id = I>>(&self, tree: &T, space_held: bool) -> bool {
        self.native_drag_source(tree, space_held).is_some()
    }

    /// The source selected by the same prospective native claim. Reading
    /// it neither advances the sequence nor fires a lift or ClaimStart.
    pub fn native_drag_source<T: PointerTree<Id = I>>(&self, tree: &T, space_held: bool) -> Option<I> {
        let seq = self.sequence.as_ref()?;
        if self.pending_press.is_some()
            || seq.button != PointerButton::Primary
            || seq.prevented
            || seq.immediate
            || seq.moved
            || seq.claim.is_some()
            || seq.claim_ended
            || seq.capture.is_none_or(|target| !tree.can_receive(target))
        {
            return None;
        }
        let claim = if seq.pointer_type == PointerType::Touch {
            lift_claim(tree, seq)
        } else {
            decide_claim(tree, seq, space_held, Point { x: 0.0, y: 0.0 })
        };
        claim.filter(|claim| claim.kind == ClaimKind::Drag).map(|claim| claim.thing)
    }

    /// Current provider-query eligibility, after the actual touch lift timer.
    /// It observes the canonical source without creating movement or a claim.
    pub fn native_provider_source<T: PointerTree<Id = I>>(&self, tree: &T, space_held: bool) -> Option<I> {
        let seq = self.sequence.as_ref()?;
        if seq.pointer_type == PointerType::Touch
            && !seq.lifted.is_some_and(|claim| claim.kind == ClaimKind::Drag)
        {
            return None;
        }
        self.native_drag_source(tree, space_held)
    }

    /// The same completed press grants a source reservation; no gesture starts.
    pub fn reserve_native_drag(&mut self, source: I) -> bool {
        let Some(seq) = self.sequence.as_mut() else { return false };
        if self.pending_press.is_some()
            || seq.prevented
            || seq.claim.is_some()
            || seq.claim_ended
            || seq.capture.is_none()
        {
            return false;
        }
        seq.reserved_drag = Some(source);
        true
    }

    pub fn native_drag_slop(&self) -> Option<f32> {
        let seq = self.sequence.as_ref()?;
        Some(if seq.pointer_type == PointerType::Touch && seq.zone == Some(Zone::TextCaret) {
            SLOP_TEXT_CARET_VIEWPORT_PX
        } else {
            self.slop_squared(seq.pointer_type).sqrt()
        })
    }

    /// Consumes a genuine platform-begin receipt through the ordinary claim
    /// owner. A provider query is not a lift, timer, movement or PointerInput.
    pub fn begin_native_drag<T: PointerTree<Id = I>>(
        &mut self,
        tree: &T,
        source: I,
        position: Point,
        origin: Point,
        out: &mut Vec<PointerStep<I>>,
    ) -> bool {
        let Some(pointer_type) = self.sequence.as_ref().map(|seq| seq.pointer_type) else { return false };
        let Some(slop) = self.native_drag_slop() else { return false };
        let slop_squared = slop * slop;
        let Some(seq) = self.sequence.as_mut() else { return false };
        if !position.x.is_finite()
            || !position.y.is_finite()
            || !origin.x.is_finite()
            || !origin.y.is_finite()
            || seq.reserved_drag != Some(source)
            || seq.prevented
            || seq.claim_ended
            || seq.capture.is_none()
            || !tree.can_receive(source)
        {
            return false;
        }
        if let Some(claim) = seq.claim {
            return claim.kind == ClaimKind::Drag && claim.thing == source;
        }
        if distance_squared(position, origin) <= slop_squared
            || pointer_type == PointerType::Touch
                && !seq.lifted.is_some_and(|claim| claim.kind == ClaimKind::Drag && claim.thing == source)
        {
            return false;
        }
        let claim = Claim { kind: ClaimKind::Drag, thing: source };
        seq.moved = true;
        seq.claim = Some(claim);
        out.push(PointerStep::ClaimStart(claim));
        out.push(PointerStep::ClaimMove {
            claim,
            position,
            delta: sub(position, origin),
            total: sub(position, origin),
        });
        seq.last_claim_point = position;
        seq.last_move_point = position;
        if pointer_type != PointerType::Touch {
            self.position = Some(position);
        }
        true
    }

    /// The first touch's long-press deadline (06 §5.8 item 3). A press
    /// must finish dispatch before its timer can become eligible.
    pub fn long_press_due(&self) -> Option<f64> {
        let seq = self.sequence.as_ref()?;
        if seq.pointer_type != PointerType::Touch
            || seq.button != PointerButton::Primary
            || seq.capture.is_none()
            || seq.moved
            || seq.long_pressed
            || seq.claim.is_some()
            || self.pending_press.is_some()
        {
            return None;
        }
        Some(seq.press_at + LONG_PRESS_MS)
    }

    /// Runs a due long-press once. Drag and reorder sources lift instead
    /// of dispatching; a later SLOP crossing uses the ordinary claim order.
    pub fn advance_long_press<T: PointerTree<Id = I>>(
        &mut self,
        t: f64,
        tree: &T,
        out: &mut Vec<PointerStep<I>>,
    ) {
        let Some(due) = self.long_press_due() else { return };
        if t < due {
            return;
        }
        let Some(capture) = self.sequence.as_ref().and_then(|s| s.capture) else { return };
        if !tree.can_receive(capture) {
            self.cancel(CancelCause::CaptureLost, tree, out);
            return;
        }
        let Some(seq) = self.sequence.as_mut() else { return };
        seq.long_pressed = true;
        if seq.zone == Some(Zone::TextCaret) {
            seq.zone = None;
        }
        if let Some(claim) = lift_claim(tree, seq) {
            seq.lifted = Some(claim);
            return;
        }
        out.push(PointerStep::FollowUp(FollowUp::LongPress {
            event: PointerEvent {
                kind: PointerEventKind::LongPress,
                target: capture,
                over: seq.last_hit,
                position: seq.last_move_point,
                delta: sub(seq.last_move_point, seq.press_point),
                button: Some(seq.button),
                pointer_type: seq.pointer_type,
                pressure: seq.pressure,
                modifiers: seq.modifiers,
                count: 1,
                cancelled: false,
                moved: false,
            },
            builtins: !seq.prevented,
        }));
    }

    fn slop_squared(&self, pointer_type: PointerType) -> f32 {
        let screen =
            if pointer_type == PointerType::Touch { SLOP_TOUCH_SCREEN_PX } else { SLOP_MOUSE_SCREEN_PX };
        let slop = screen / self.density;
        slop * slop
    }

    fn pressure(input: &PointerInput) -> f32 {
        match input.pointer_type {
            PointerType::Mouse => {
                if input.buttons.is_empty() {
                    0.0
                } else {
                    0.5
                }
            }
            _ => input.pressure.clamp(0.0, 1.0),
        }
    }

    fn event(input: &PointerInput, kind: PointerEventKind, target: I, over: Option<I>) -> PointerEvent<I> {
        PointerEvent {
            kind,
            target,
            over,
            position: input.position,
            delta: Point { x: 0.0, y: 0.0 },
            button: None,
            pointer_type: input.pointer_type,
            pressure: Self::pressure(input),
            modifiers: input.modifiers,
            count: 1,
            cancelled: false,
            moved: false,
        }
    }

    /// Routes any pointer input by its phase. `space_held` is whether
    /// `interaction.keyboard.held` contains `Space`.
    pub fn input<T: PointerTree<Id = I>>(
        &mut self,
        input: &PointerInput,
        t: f64,
        hit: PressHit<I>,
        tree: &T,
        space_held: bool,
        out: &mut Vec<PointerStep<I>>,
    ) {
        match input.kind {
            PointerPhase::Down => self.down(input, t, hit, tree, space_held, out),
            PointerPhase::Move => self.moved(input, hit.target, tree, space_held, out),
            PointerPhase::Up => self.up(input, hit.target, tree, out),
            PointerPhase::Cancel => {
                self.touches.retain(|&p| p != input.pointer);
                if self.sequence.as_ref().is_some_and(|s| s.pointer == input.pointer) {
                    self.cancel(CancelCause::Shell, tree, out);
                }
            }
            PointerPhase::Leave => self.leave(),
        }
    }

    /// A button went down or a pen touched.
    pub fn down<T: PointerTree<Id = I>>(
        &mut self,
        input: &PointerInput,
        t: f64,
        hit: PressHit<I>,
        tree: &T,
        space_held: bool,
        out: &mut Vec<PointerStep<I>>,
    ) {
        if input.pointer_type == PointerType::Touch {
            if !self.touches.contains(&input.pointer) {
                self.touches.push(input.pointer);
            }
            // A second contact cancels the first's press and claim; any
            // other contact, and a touch during a mouse or pen sequence,
            // is ignored (06 §5.8 item 4).
            if self.touches.len() == 2 && self.sequence.as_ref().is_some_and(|s| s.pointer == self.touches[0])
            {
                self.cancel(CancelCause::SecondContact, tree, out);
            }
            if self.touches.len() > 1 || self.sequence.is_some() {
                return;
            }
        } else {
            self.position = Some(input.position);
        }
        let button = input.button.unwrap_or(PointerButton::Primary);
        if let Some(seq) = self.sequence.as_mut() {
            if seq.pointer != input.pointer || seq.button == button {
                return;
            }
            seq.extra_buttons |= button_bit(button);
            if let (Some(capture), false) = (seq.capture, seq.immediate) {
                let mut event = Self::event(input, PointerEventKind::Press, capture, hit.target);
                event.button = Some(button);
                out.push(PointerStep::Dispatch(event));
                self.pending_press = Some(PendingPress {
                    button,
                    starts_sequence: false,
                    position: input.position,
                    modifiers: input.modifiers,
                });
            }
            return;
        }
        self.pending_press = None;
        let Some(target) = hit.target else { return };
        let count = if button == PointerButton::Primary { self.count_press(input, t) } else { 1 };
        let mut seq = Sequence {
            pointer: input.pointer,
            pointer_type: input.pointer_type,
            button,
            press_point: input.position,
            press_at: t,
            press_target: Some(target),
            capture: None,
            last_move_point: input.position,
            last_hit: hit.target,
            pressure: Self::pressure(input),
            last_claim_point: input.position,
            count,
            modifiers: input.modifiers,
            zone: hit.zone,
            scrollbar: hit.scrollbar,
            prevented: false,
            immediate: false,
            moved: false,
            long_pressed: false,
            lifted: None,
            claim: None,
            reserved_drag: None,
            claim_ended: false,
            extra_buttons: 0,
        };
        let immediate_entry: Option<fn(PanDrag) -> bool> = match button {
            PointerButton::Middle => Some(|pan| pan.middle),
            PointerButton::Primary if space_held && input.pointer_type != PointerType::Touch => {
                Some(|pan| pan.space)
            }
            _ => None,
        };
        if let Some(entry) = immediate_entry
            && let Some(pan_thing) =
                nearest(tree, target, |id| tree.enabled(id) && !tree.claims(id).pan.is_empty())
            && entry(tree.claims(pan_thing).pan)
        {
            let claim = Claim { kind: ClaimKind::ScrollPan, thing: pan_thing };
            seq.immediate = true;
            seq.moved = false;
            seq.capture = Some(pan_thing);
            seq.claim = Some(claim);
            self.sequence = Some(seq);
            out.push(PointerStep::ClaimStart(claim));
            return;
        }
        if !tree.enabled(target) {
            self.sequence = Some(seq);
            return;
        }
        seq.capture = Some(target);
        if input.pointer_type == PointerType::Touch
            && button == PointerButton::Primary
            && hit.zone == Some(Zone::TextSelection)
            && tree.claims(target).text_selection
        {
            let claim = Claim { kind: ClaimKind::TextSelection, thing: target };
            seq.immediate = true;
            seq.claim = Some(claim);
            self.sequence = Some(seq);
            out.push(PointerStep::ClaimStart(claim));
            return;
        }
        self.sequence = Some(seq);
        let mut event = Self::event(input, PointerEventKind::Press, target, Some(target));
        event.button = Some(button);
        event.count = count;
        out.push(PointerStep::Dispatch(event));
        self.pending_press = Some(PendingPress {
            button,
            starts_sequence: true,
            position: input.position,
            modifiers: input.modifiers,
        });
    }

    /// Refreshes a press-time zone after an earlier task activated it, before
    /// the first SLOP crossing (07 §4.1).
    pub fn refresh_zone(&mut self, thing: I, zone: Zone) {
        if let Some(sequence) = &mut self.sequence
            && sequence.press_target == Some(thing)
            && !sequence.moved
            && sequence.zone.is_none()
        {
            sequence.zone = Some(zone);
        }
    }

    fn count_press(&mut self, input: &PointerInput, t: f64) -> u32 {
        let interval = effective_multi_click(self.multi_click);
        let max_distance_squared = if input.pointer_type == PointerType::Touch {
            MULTI_TAP_TOUCH_VIEWPORT_PX * MULTI_TAP_TOUCH_VIEWPORT_PX
        } else {
            self.slop_squared(input.pointer_type)
        };
        let count = match self.last_press {
            Some(last)
                if last.pointer_type == input.pointer_type
                    && t - last.t <= interval
                    && t >= last.t
                    && distance_squared(last.position, input.position) <= max_distance_squared =>
            {
                last.count.saturating_add(1)
            }
            _ => 1,
        };
        self.last_press =
            Some(LastPress { t, position: input.position, count, pointer_type: input.pointer_type });
        count
    }

    /// A press returned by `down` was dispatched; `prevented` is whether a
    /// handler ran `prevent`. Emits the press's built-ins and follow-ups:
    /// only a sequence's own primary press has built-ins, and its
    /// `prevent` also cancels the sequence's claims and click-time
    /// built-ins (06 §5.5 item 3).
    pub fn press_dispatched(&mut self, prevented: bool, out: &mut Vec<PointerStep<I>>) {
        let Some(pending) = self.pending_press.take() else { return };
        let Some(seq) = self.sequence.as_mut() else { return };
        let Some(target) = seq.capture else { return };
        if pending.starts_sequence {
            seq.prevented = prevented;
        }
        match pending.button {
            PointerButton::Primary if pending.starts_sequence && !prevented => {
                if seq.scrollbar {
                    let claim = Claim { kind: ClaimKind::Scrollbar, thing: target };
                    seq.claim = Some(claim);
                    out.push(PointerStep::ClaimStart(claim));
                } else if seq.pointer_type != PointerType::Touch {
                    out.push(PointerStep::PressBuiltins { target });
                }
            }
            PointerButton::Secondary => out.push(PointerStep::FollowUp(FollowUp::Context {
                position: pending.position,
                button: PointerButton::Secondary,
                pointer_type: seq.pointer_type,
                modifiers: pending.modifiers,
            })),
            PointerButton::Back if !prevented => out.push(PointerStep::FollowUp(FollowUp::NavigationBack)),
            _ => {}
        }
    }

    /// The pointer moved. `hit` is the deepest hit thing at the new
    /// position.
    pub fn moved<T: PointerTree<Id = I>>(
        &mut self,
        input: &PointerInput,
        hit: Option<I>,
        tree: &T,
        space_held: bool,
        out: &mut Vec<PointerStep<I>>,
    ) {
        let touch = input.pointer_type == PointerType::Touch;
        // Touch never hovers (06 §5.8 item 1).
        if touch && self.sequence.as_ref().is_none_or(|s| s.pointer != input.pointer) {
            return;
        }
        if !touch {
            self.position = Some(input.position);
        }
        // A finger can settle on a caret before choosing to drag it. This
        // same movement decision also keeps its long-press timer eligible.
        let slop_squared = if touch && self.sequence.as_ref().is_some_and(|s| s.zone == Some(Zone::TextCaret))
        {
            SLOP_TEXT_CARET_VIEWPORT_PX * SLOP_TEXT_CARET_VIEWPORT_PX
        } else {
            self.slop_squared(input.pointer_type)
        };
        let Some(seq) = self.sequence.as_mut() else {
            let Some(target) = hit.and_then(|hit| nearest(tree, hit, |id| tree.enabled(id))) else {
                self.last_hover_point = Some(input.position);
                return;
            };
            let mut event = Self::event(input, PointerEventKind::Move, target, hit);
            event.delta = self.last_hover_point.map_or(Point { x: 0.0, y: 0.0 }, |p| sub(input.position, p));
            self.last_hover_point = Some(input.position);
            out.push(PointerStep::Dispatch(event));
            return;
        };
        if seq.pointer != input.pointer {
            return;
        }
        seq.last_hit = hit;
        seq.pressure = Self::pressure(input);
        if !seq.moved && distance_squared(input.position, seq.press_point) > slop_squared {
            seq.moved = true;
            if seq.claim.is_none() && !seq.prevented {
                seq.claim = decide_claim(tree, seq, space_held, sub(input.position, seq.press_point));
                if let Some(claim) = seq.claim {
                    out.push(PointerStep::ClaimStart(claim));
                    // A touch scroll pan cancels the press; the contact
                    // dispatches no other pointer event (06 §5.6 item 5).
                    if touch
                        && claim.kind == ClaimKind::ScrollPan
                        && let Some(capture) = seq.capture.take()
                        && let Some(target) = nearest(tree, capture, |id| tree.can_receive(id))
                    {
                        out.push(PointerStep::Dispatch(PointerEvent {
                            kind: PointerEventKind::Release,
                            target,
                            over: None,
                            position: input.position,
                            delta: sub(input.position, seq.press_point),
                            button: Some(seq.button),
                            pointer_type: seq.pointer_type,
                            pressure: 0.0,
                            modifiers: seq.modifiers,
                            count: 1,
                            cancelled: true,
                            moved: true,
                        }));
                    }
                }
            }
        }
        if let (Some(claim), false) = (seq.claim, seq.claim_ended) {
            out.push(PointerStep::ClaimMove {
                claim,
                position: input.position,
                delta: sub(input.position, seq.last_claim_point),
                total: sub(input.position, seq.press_point),
            });
            seq.last_claim_point = input.position;
        }
        if !touch {
            self.last_hover_point = Some(input.position);
        }
        if seq.immediate {
            return;
        }
        let Some(capture) = seq.capture else { return };
        let mut event = Self::event(input, PointerEventKind::Move, capture, hit);
        event.delta = sub(input.position, seq.last_move_point);
        seq.last_move_point = input.position;
        out.push(PointerStep::Dispatch(event));
    }

    /// A button went up or a pen lifted. `hit` is the deepest hit thing at
    /// the release position.
    pub fn up<T: PointerTree<Id = I>>(
        &mut self,
        input: &PointerInput,
        hit: Option<I>,
        tree: &T,
        out: &mut Vec<PointerStep<I>>,
    ) {
        let touch = input.pointer_type == PointerType::Touch;
        if touch {
            self.touches.retain(|&p| p != input.pointer);
        } else {
            self.position = Some(input.position);
            self.last_hover_point = Some(input.position);
        }
        let Some(seq) = self.sequence.as_mut() else { return };
        if seq.pointer != input.pointer {
            return;
        }
        let button = input.button.unwrap_or(seq.button);
        if button != seq.button {
            if seq.extra_buttons & button_bit(button) == 0 {
                return;
            }
            seq.extra_buttons &= !button_bit(button);
            if let (Some(capture), false) = (seq.capture, seq.immediate) {
                let mut event = Self::event(input, PointerEventKind::Release, capture, hit);
                event.button = Some(button);
                event.delta = sub(input.position, seq.press_point);
                event.moved = seq.moved;
                out.push(PointerStep::Dispatch(event));
            }
            return;
        }
        let Some(seq) = self.sequence.take() else { return };
        if !seq.immediate
            && let Some(capture) = seq.capture
            && let Some(target) = nearest(tree, capture, |id| tree.can_receive(id))
        {
            let mut event = Self::event(input, PointerEventKind::Release, target, hit);
            event.button = Some(button);
            event.delta = sub(input.position, seq.press_point);
            event.moved = seq.moved;
            out.push(PointerStep::Dispatch(event));
        }
        if let (Some(claim), false) = (seq.claim, seq.claim_ended) {
            out.push(PointerStep::ClaimEnd { claim, cancelled: false });
        }
        if seq.immediate
            || seq.claim.is_some()
            || seq.long_pressed
            || button != PointerButton::Primary
            || seq.capture.is_none()
        {
            return;
        }
        let (Some(press_target), Some(hit)) = (seq.press_target, hit) else { return };
        let Some(from) = nearest(tree, press_target, |id| tree.mounted(id)) else { return };
        let Some(target) = common_ancestor(tree, from, hit) else { return };
        if !tree.enabled(target) {
            return;
        }
        let mut event = Self::event(input, PointerEventKind::Click, target, Some(hit));
        event.button = Some(PointerButton::Primary);
        event.delta = sub(input.position, seq.press_point);
        event.count = seq.count;
        event.moved = seq.moved;
        // Touch: `release`, `tap`, `click` (06 §5.8 item 2).
        if touch {
            let tap = PointerEvent { kind: PointerEventKind::Tap, ..event };
            out.push(PointerStep::FollowUp(FollowUp::Tap { event: tap, builtins: !seq.prevented }));
        }
        out.push(PointerStep::FollowUp(FollowUp::Click {
            event,
            builtins: !seq.prevented,
            double_click: seq.count == 2,
        }));
    }

    /// Cancels the running sequence without a physical release (06 §5.5):
    /// a shell cancel, the window losing system focus, or the capture
    /// target becoming unable to receive events. The runtime checks the
    /// capture target after each maintenance.
    pub fn cancel<T: PointerTree<Id = I>>(
        &mut self,
        cause: CancelCause,
        tree: &T,
        out: &mut Vec<PointerStep<I>>,
    ) {
        if cause == CancelCause::WindowBlur {
            self.touches.clear();
        }
        let Some(seq) = self.sequence.take() else { return };
        if cause == CancelCause::WindowBlur {
            self.position = None;
        }
        if !seq.immediate
            && let Some(capture) = seq.capture
            && let Some(target) = nearest(tree, capture, |id| tree.can_receive(id))
        {
            let position = seq.last_move_point;
            out.push(PointerStep::Dispatch(PointerEvent {
                kind: PointerEventKind::Release,
                target,
                over: None,
                position,
                delta: sub(position, seq.press_point),
                button: Some(seq.button),
                pointer_type: seq.pointer_type,
                pressure: 0.0,
                modifiers: seq.modifiers,
                count: 1,
                cancelled: true,
                moved: seq.moved,
            }));
        }
        if let (Some(claim), false) = (seq.claim, seq.claim_ended) {
            out.push(PointerStep::ClaimEnd { claim, cancelled: true });
        }
    }

    /// Escape during a claimed gesture ends the gesture instead of reaching
    /// the keys (06 §5.6 item 7). Returns whether Escape was taken; when it
    /// was, the key is not dispatched. The sequence goes on without a
    /// claim and still produces no click.
    pub fn escape(&mut self, out: &mut Vec<PointerStep<I>>) -> bool {
        let Some(seq) = self.sequence.as_mut() else { return false };
        match seq.claim {
            Some(claim) if !seq.claim_ended => {
                seq.claim_ended = true;
                out.push(PointerStep::ClaimEnd { claim, cancelled: true });
                true
            }
            _ => false,
        }
    }

    /// The pointer left the window: hover ends and the position is `none`
    /// (06 §4.13 item 5). A captured sequence goes on.
    pub fn leave(&mut self) {
        self.position = None;
        self.last_hover_point = None;
    }
}

fn lift_claim<T: PointerTree>(tree: &T, seq: &Sequence<T::Id>) -> Option<Claim<T::Id>> {
    if let Some(source) = seq.reserved_drag {
        return (!seq.prevented && tree.can_receive(source))
            .then_some(Claim { kind: ClaimKind::Drag, thing: source });
    }
    let mut at = seq.press_target.filter(|_| !seq.prevented);
    while let Some(id) = at {
        if tree.enabled(id) {
            let offer = tree.claims(id);
            let kind = if offer.draggable {
                Some(ClaimKind::Drag)
            } else if offer.reorder_child {
                Some(ClaimKind::Reorder)
            } else {
                None
            };
            if let Some(kind) = kind {
                return Some(Claim { kind, thing: id });
            }
        }
        at = tree.parent(id);
    }
    None
}

/// The claim decision at the first SLOP crossing (06 §5.6 item 2), walking
/// up from the press target. Only enabled things claim; a dropped sequence
/// (disabled press target) can still be claimed for a scroll pan.
fn decide_claim<T: PointerTree>(
    tree: &T,
    seq: &Sequence<T::Id>,
    space_held: bool,
    movement: Point,
) -> Option<Claim<T::Id>> {
    let primary = match seq.button {
        PointerButton::Primary => true,
        PointerButton::Middle => false,
        _ => return None,
    };
    let dropped = seq.capture.is_none();
    // Touch decides by the movement's dominant axis: a single-axis movable
    // only along it, and the scroll pan the wheel would take, scrolling
    // against the finger. Drags, reorders and text selection need a lift
    // or handles on touch (06 §5.6 item 2, §5.8).
    let touch = seq.pointer_type == PointerType::Touch;
    if let Some(source) = seq.reserved_drag
        && primary
        && !dropped
        && (!touch || seq.lifted.is_some_and(|claim| claim.kind == ClaimKind::Drag && claim.thing == source))
    {
        return (!seq.prevented && tree.can_receive(source))
            .then_some(Claim { kind: ClaimKind::Drag, thing: source });
    }
    let along_x = movement.x.abs() >= movement.y.abs();
    let touch_pan = seq.press_target.filter(|_| touch).and_then(|from| {
        let direction =
            if along_x { Point { x: -movement.x, y: 0.0 } } else { Point { x: 0.0, y: -movement.y } };
        tree.touch_pan(from, direction)
    });
    let mut at = seq.press_target;
    while let Some(id) = at {
        if tree.enabled(id) {
            let offer = tree.claims(id);
            let claim = |kind| Some(Claim { kind, thing: id });
            if primary && !dropped {
                if Some(id) == seq.press_target {
                    match seq.zone {
                        Some(Zone::Resize) if offer.resizable => return claim(ClaimKind::Resize),
                        Some(Zone::Resize) => {}
                        Some(Zone::Rotate) => return claim(ClaimKind::Rotate),
                        Some(Zone::TextSelection) => {}
                        Some(Zone::TextCaret) if touch && offer.text_selection => {
                            return claim(ClaimKind::TextSelection);
                        }
                        Some(Zone::TextCaret) => {}
                        None => {}
                    }
                }
                let (x, y) = offer.movable_axes;
                if offer.movable && (!touch || if along_x { x } else { y }) {
                    return claim(ClaimKind::Move);
                }
                if !touch || seq.lifted.is_some_and(|c| c.thing == id) {
                    if offer.draggable && (!touch || seq.lifted.is_some_and(|c| c.kind == ClaimKind::Drag)) {
                        return claim(ClaimKind::Drag);
                    }
                    if offer.reorder_child
                        && (!touch || seq.lifted.is_some_and(|c| c.kind == ClaimKind::Reorder))
                    {
                        return claim(ClaimKind::Reorder);
                    }
                    if !touch && offer.text_selection {
                        return claim(ClaimKind::TextSelection);
                    }
                }
            }
            let pans = if touch {
                touch_pan == Some(id)
            } else if primary {
                offer.pan.primary || (space_held && offer.pan.space)
            } else {
                offer.pan.middle
            };
            if pans {
                return claim(ClaimKind::ScrollPan);
            }
        }
        at = tree.parent(id);
    }
    None
}

/// The hover chain and its transitions (06 §4.13).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HoverTracker<I> {
    chain: Vec<I>,
    next: Vec<I>,
}

impl<I: Copy + PartialEq> HoverTracker<I> {
    pub fn new() -> Self {
        HoverTracker { chain: Vec::new(), next: Vec::new() }
    }

    /// Whether `id` is hovered.
    pub fn is_hovered(&self, id: I) -> bool {
        self.chain.contains(&id)
    }

    /// Recomputes hover for a hit target. `hovering` is false for touch,
    /// a pen off the surface's hover range and a pointer outside the
    /// window. Appends the things whose hover ends, deepest first, to
    /// `leaves`, and those whose hover starts, outermost first, to `enters`.
    pub fn update<T: PointerTree<Id = I>>(
        &mut self,
        hit: Option<I>,
        hovering: bool,
        tree: &T,
        leaves: &mut Vec<I>,
        enters: &mut Vec<I>,
    ) {
        self.next.clear();
        if hovering {
            let mut at = hit;
            while let Some(id) = at {
                if tree.enabled(id) {
                    self.next.push(id);
                }
                at = tree.parent(id);
            }
        }
        leaves.extend(self.chain.iter().copied().filter(|id| !self.next.contains(id)));
        enters.extend(self.next.iter().rev().copied().filter(|id| !self.chain.contains(id)));
        std::mem::swap(&mut self.chain, &mut self.next);
    }
}

#[cfg(test)]
impl<I: Copy + PartialEq> PointerMachine<I> {
    pub(crate) fn oracle_snapshot(
        &self,
        thing: &mut impl FnMut(I) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::engine::oracle::{boolean, modifiers, optional, point, real, record, sequence, tag, uint};
        fn claim<I: Copy>(
            c: Claim<I>,
            f: &mut impl FnMut(I) -> crate::runtime::OracleValue,
        ) -> crate::runtime::OracleValue {
            record([("kind", tag(c.kind)), ("thing", f(c.thing))])
        }
        record([
            ("density-bits", uint(u64::from(self.density.to_bits()))),
            ("multi-click", optional(self.multi_click, real)),
            (
                "sequence",
                optional(self.sequence.as_ref(), |s| {
                    record([
                        ("pointer", uint(s.pointer)),
                        ("pointer-type", tag(s.pointer_type)),
                        ("button", tag(s.button)),
                        ("press-point", point(s.press_point)),
                        ("press-at", real(s.press_at)),
                        ("press-target", optional(s.press_target, &mut *thing)),
                        ("capture", optional(s.capture, &mut *thing)),
                        ("last-move-point", point(s.last_move_point)),
                        ("last-hit", optional(s.last_hit, &mut *thing)),
                        ("pressure-bits", uint(u64::from(s.pressure.to_bits()))),
                        ("last-claim-point", point(s.last_claim_point)),
                        ("count", uint(u64::from(s.count))),
                        ("modifiers", modifiers(s.modifiers)),
                        ("zone", optional(s.zone, tag)),
                        ("scrollbar", boolean(s.scrollbar)),
                        ("prevented", boolean(s.prevented)),
                        ("immediate", boolean(s.immediate)),
                        ("moved", boolean(s.moved)),
                        ("long-pressed", boolean(s.long_pressed)),
                        ("lifted", optional(s.lifted, |c| claim(c, thing))),
                        ("claim", optional(s.claim, |c| claim(c, thing))),
                        ("reserved-drag", optional(s.reserved_drag, &mut *thing)),
                        ("claim-ended", boolean(s.claim_ended)),
                        ("extra-buttons", uint(u64::from(s.extra_buttons))),
                    ])
                }),
            ),
            (
                "last-press",
                optional(self.last_press.as_ref(), |p| {
                    record([
                        ("time", real(p.t)),
                        ("position", point(p.position)),
                        ("count", uint(u64::from(p.count))),
                        ("type", tag(p.pointer_type)),
                    ])
                }),
            ),
            ("last-hover-point", optional(self.last_hover_point, point)),
            ("position", optional(self.position, point)),
            (
                "pending-press",
                optional(self.pending_press.as_ref(), |p| {
                    record([
                        ("button", tag(p.button)),
                        ("starts-sequence", boolean(p.starts_sequence)),
                        ("position", point(p.position)),
                        ("modifiers", modifiers(p.modifiers)),
                    ])
                }),
            ),
            ("touches", sequence(self.touches.iter().copied().map(uint))),
        ])
    }
}
#[cfg(test)]
impl<I: Copy + PartialEq> HoverTracker<I> {
    pub(crate) fn oracle_snapshot(
        &self,
        thing: &mut impl FnMut(I) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        // `next` is cleared before every read; only chain is an emitted-hover
        // semantic baseline. Scratch contents/capacity are not future state.
        crate::runtime::oracle::sequence(self.chain.iter().copied().map(thing))
    }
}
#[cfg(test)]
pub(crate) fn oracle_event<I: Copy>(
    e: &PointerEvent<I>,
    thing: &mut impl FnMut(I) -> crate::runtime::OracleValue,
) -> crate::runtime::OracleValue {
    use crate::engine::oracle::{boolean, modifiers, optional, point, record, tag, uint};
    record([
        ("kind", tag(e.kind)),
        ("target", thing(e.target)),
        ("over", optional(e.over, thing)),
        ("position", point(e.position)),
        ("delta", point(e.delta)),
        ("button", optional(e.button, tag)),
        ("pointer-type", tag(e.pointer_type)),
        ("pressure-bits", uint(u64::from(e.pressure.to_bits()))),
        ("modifiers", modifiers(e.modifiers)),
        ("count", uint(u64::from(e.count))),
        ("cancelled", boolean(e.cancelled)),
        ("moved", boolean(e.moved)),
    ])
}
#[cfg(test)]
pub(crate) fn oracle_follow_up<I: Copy>(
    e: &FollowUp<I>,
    thing: &mut impl FnMut(I) -> crate::runtime::OracleValue,
) -> crate::runtime::OracleValue {
    use crate::engine::oracle::{boolean, modifiers, point, record, tag, text};
    match e {
        FollowUp::Click { event, builtins, double_click } => record([
            ("kind", text("click")),
            ("event", oracle_event(event, thing)),
            ("builtins", boolean(*builtins)),
            ("double-click", boolean(*double_click)),
        ]),
        FollowUp::Tap { event, builtins } => record([
            ("kind", text("tap")),
            ("event", oracle_event(event, thing)),
            ("builtins", boolean(*builtins)),
        ]),
        FollowUp::LongPress { event, builtins } => record([
            ("kind", text("long-press")),
            ("event", oracle_event(event, thing)),
            ("builtins", boolean(*builtins)),
        ]),
        FollowUp::Context { position, button, pointer_type, modifiers: m } => record([
            ("kind", text("context")),
            ("position", point(*position)),
            ("button", tag(button)),
            ("pointer-type", tag(pointer_type)),
            ("modifiers", modifiers(*m)),
        ]),
        FollowUp::NavigationBack => text("navigation-back"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    struct Node {
        parent: Option<u32>,
        enabled: bool,
        mounted: bool,
        claims: ClaimOffer,
        /// The axes a wheel would scroll this thing along, `(x, y)`.
        scrolls: (bool, bool),
    }

    /// 0 root; 1 panel (in 0); 2 button (in 1); 3 other (in 0);
    /// 4 disabled (in 1); 5 label (in 2).
    struct Tree {
        nodes: Vec<Node>,
    }

    impl Tree {
        fn new() -> Self {
            let node = |parent| Node {
                parent,
                enabled: true,
                mounted: true,
                claims: ClaimOffer::default(),
                scrolls: (false, false),
            };
            let mut nodes =
                vec![node(None), node(Some(0)), node(Some(1)), node(Some(0)), node(Some(1)), node(Some(2))];
            nodes[4].enabled = false;
            Tree { nodes }
        }

        fn claims(mut self, id: u32, claims: ClaimOffer) -> Self {
            self.nodes[id as usize].claims = claims;
            self
        }

        fn scrolls(mut self, id: u32, x: bool, y: bool) -> Self {
            self.nodes[id as usize].scrolls = (x, y);
            self
        }
    }

    impl PointerTree for Tree {
        type Id = u32;
        fn parent(&self, id: u32) -> Option<u32> {
            self.nodes.get(id as usize).and_then(|n| n.parent)
        }
        fn mounted(&self, id: u32) -> bool {
            self.nodes.get(id as usize).is_some_and(|n| n.mounted)
        }
        fn enabled(&self, id: u32) -> bool {
            self.nodes.get(id as usize).is_some_and(|n| n.enabled)
        }
        fn can_receive(&self, id: u32) -> bool {
            self.mounted(id) && self.enabled(id)
        }
        fn claims(&self, id: u32) -> ClaimOffer {
            self.nodes.get(id as usize).map(|n| n.claims).unwrap_or_default()
        }
        fn touch_pan(&self, from: u32, direction: Point) -> Option<u32> {
            let mut at = Some(from);
            while let Some(id) = at {
                let (x, y) = self.nodes.get(id as usize)?.scrolls;
                if (direction.x != 0.0 && x) || (direction.y != 0.0 && y) {
                    return Some(id);
                }
                at = self.parent(id);
            }
            None
        }
    }

    fn input(kind: PointerPhase, button: PointerButton, x: f32, y: f32) -> PointerInput {
        let buttons = if kind == PointerPhase::Down { vec![button] } else { Vec::new() };
        PointerInput {
            kind,
            pointer: 1,
            pointer_type: PointerType::Mouse,
            button: Some(button),
            buttons,
            position: Point { x, y },
            pressure: 0.0,
            modifiers: Modifiers::default(),
        }
    }

    fn mv(x: f32, y: f32) -> PointerInput {
        let mut i = input(PointerPhase::Move, PointerButton::Primary, x, y);
        i.button = None;
        i
    }

    struct Harness {
        machine: PointerMachine<u32>,
        tree: Tree,
        out: Vec<PointerStep<u32>>,
        space: bool,
    }

    impl Harness {
        fn new(tree: Tree) -> Self {
            Harness { machine: PointerMachine::new(1.0, None), tree, out: Vec::new(), space: false }
        }

        fn down(&mut self, t: f64, button: PointerButton, x: f32, hit: Option<u32>) -> Vec<PointerStep<u32>> {
            self.out.clear();
            let i = input(PointerPhase::Down, button, x, 0.0);
            self.machine.down(&i, t, PressHit::thing(hit), &self.tree, self.space, &mut self.out);
            self.out.clone()
        }

        fn dispatched(&mut self, prevented: bool) -> Vec<PointerStep<u32>> {
            self.out.clear();
            self.machine.press_dispatched(prevented, &mut self.out);
            self.out.clone()
        }

        fn click(&mut self, t: f64, button: PointerButton, x: f32, hit: u32) -> Vec<PointerStep<u32>> {
            let mut all = self.down(t, button, x, Some(hit));
            all.extend(self.dispatched(false));
            all.extend(self.up(button, x, Some(hit)));
            all
        }

        fn mv(&mut self, x: f32, hit: Option<u32>) -> Vec<PointerStep<u32>> {
            self.out.clear();
            self.machine.moved(&mv(x, 0.0), hit, &self.tree, self.space, &mut self.out);
            self.out.clone()
        }

        fn up(&mut self, button: PointerButton, x: f32, hit: Option<u32>) -> Vec<PointerStep<u32>> {
            self.out.clear();
            self.machine.up(&input(PointerPhase::Up, button, x, 0.0), hit, &self.tree, &mut self.out);
            self.out.clone()
        }
    }

    fn dispatch(step: &PointerStep<u32>) -> Option<PointerEvent<u32>> {
        match step {
            PointerStep::Dispatch(event) => Some(*event),
            _ => None,
        }
    }

    fn click_of(steps: &[PointerStep<u32>]) -> Option<(PointerEvent<u32>, bool, bool)> {
        steps.iter().find_map(|step| match step {
            PointerStep::FollowUp(FollowUp::Click { event, builtins, double_click }) => {
                Some((*event, *builtins, *double_click))
            }
            _ => None,
        })
    }

    #[test]
    fn press_release_click() {
        let mut h = Harness::new(Tree::new());
        let steps = h.down(0.0, PointerButton::Primary, 10.0, Some(2));
        let press = dispatch(&steps[0]).unwrap();
        assert_eq!(
            (press.kind, press.target, press.count, press.pressure),
            (PointerEventKind::Press, 2, 1, 0.5)
        );
        assert_eq!(h.machine.capture_target(), Some(2));
        assert_eq!(h.dispatched(false), [PointerStep::PressBuiltins { target: 2 }]);
        let steps = h.up(PointerButton::Primary, 11.0, Some(2));
        let release = dispatch(&steps[0]).unwrap();
        assert_eq!(
            (release.kind, release.target, release.delta.x, release.moved),
            (PointerEventKind::Release, 2, 1.0, false)
        );
        let (click, builtins, double) = click_of(&steps).unwrap();
        assert_eq!((click.target, click.count, click.position.x, click.delta.x), (2, 1, 11.0, 1.0));
        assert!(builtins && !double);
        assert_eq!(h.machine.capture_target(), None);
    }

    #[test]
    fn click_targets_the_common_ancestor() {
        let mut h = Harness::new(Tree::new());
        h.down(0.0, PointerButton::Primary, 0.0, Some(5));
        h.dispatched(false);
        let steps = h.up(PointerButton::Primary, 0.0, Some(3));
        assert_eq!(dispatch(&steps[0]).unwrap().target, 5);
        assert_eq!(click_of(&steps).unwrap().0.target, 0);
        h.down(1000.0, PointerButton::Primary, 0.0, Some(5));
        h.dispatched(false);
        assert_eq!(click_of(&h.up(PointerButton::Primary, 0.0, None)), None);
    }

    #[test]
    fn click_starts_from_the_nearest_mounted_ancestor() {
        let mut h = Harness::new(Tree::new());
        h.down(0.0, PointerButton::Primary, 0.0, Some(5));
        h.dispatched(false);
        h.tree.nodes[5].mounted = false;
        let steps = h.up(PointerButton::Primary, 0.0, Some(2));
        assert_eq!(dispatch(&steps[0]).unwrap().target, 2);
        assert_eq!(click_of(&steps).unwrap().0.target, 2);
    }

    #[test]
    fn click_on_a_disabled_common_ancestor_drops() {
        let mut h = Harness::new(Tree::new());
        h.down(0.0, PointerButton::Primary, 0.0, Some(3));
        h.dispatched(false);
        h.tree.nodes[0].enabled = false;
        let steps = h.up(PointerButton::Primary, 0.0, Some(4));
        assert_eq!(dispatch(&steps[0]).unwrap().target, 3);
        assert!(click_of(&steps).is_none());
    }

    #[test]
    fn moves_never_cancel_the_click_without_a_claim() {
        let mut h = Harness::new(Tree::new());
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        h.dispatched(false);
        let steps = h.mv(2.0, Some(2));
        let first = dispatch(&steps[0]).unwrap();
        assert_eq!((first.kind, first.target, first.delta.x), (PointerEventKind::Move, 2, 2.0));
        let steps = h.mv(50.0, Some(3));
        let second = dispatch(&steps[0]).unwrap();
        assert_eq!((second.target, second.over, second.delta.x), (2, Some(3), 48.0));
        let steps = h.up(PointerButton::Primary, 50.0, Some(3));
        assert!(dispatch(&steps[0]).unwrap().moved);
        let (click, _, _) = click_of(&steps).unwrap();
        assert!(click.moved);
        assert_eq!(click.target, 0);
    }

    #[test]
    fn click_count_follows_multi_click() {
        let mut h = Harness::new(Tree::new());
        assert_eq!(click_of(&h.click(0.0, PointerButton::Primary, 0.0, 2)).unwrap().0.count, 1);
        let (second, _, double) = click_of(&h.click(300.0, PointerButton::Primary, 2.0, 2)).unwrap();
        assert!(second.count == 2 && double);
        let (third, _, double) = click_of(&h.click(700.0, PointerButton::Primary, 2.0, 2)).unwrap();
        assert!(third.count == 3 && !double);
        assert_eq!(click_of(&h.click(1300.0, PointerButton::Primary, 2.0, 2)).unwrap().0.count, 1);
        assert_eq!(click_of(&h.click(1400.0, PointerButton::Primary, 9.0, 2)).unwrap().0.count, 1);
        h.machine.set_multi_click(Some(100.0));
        assert_eq!(click_of(&h.click(1600.0, PointerButton::Primary, 9.0, 2)).unwrap().0.count, 1);
        h.machine.set_multi_click(None);
        assert_eq!(click_of(&h.click(1700.0, PointerButton::Primary, 9.0, 2)).unwrap().0.count, 2);
    }

    #[test]
    fn slop_is_measured_in_screen_px() {
        let mover = ClaimOffer { movable: true, ..ClaimOffer::default() };
        let mut h = Harness::new(Tree::new().claims(1, mover));
        h.machine.set_density(2.0);
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        h.dispatched(false);
        let steps = h.mv(2.0, Some(2));
        assert_eq!(steps[0], PointerStep::ClaimStart(Claim { kind: ClaimKind::Move, thing: 1 }));
    }

    #[test]
    fn slop_crossing_claims_and_suppresses_the_click() {
        let mover = ClaimOffer { movable: true, ..ClaimOffer::default() };
        let mut h = Harness::new(Tree::new().claims(1, mover));
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        h.dispatched(false);
        assert_eq!(dispatch(&h.mv(3.0, Some(2))[0]).unwrap().kind, PointerEventKind::Move);
        let steps = h.mv(4.0, Some(2));
        let claim = Claim { kind: ClaimKind::Move, thing: 1 };
        assert_eq!(steps[0], PointerStep::ClaimStart(claim));
        assert!(
            matches!(steps[1], PointerStep::ClaimMove { total, delta, .. } if total.x == 4.0 && delta.x == 4.0)
        );
        assert_eq!(dispatch(&steps[2]).unwrap().target, 2);
        let steps = h.mv(10.0, Some(2));
        assert!(matches!(steps[0], PointerStep::ClaimMove { delta, .. } if delta.x == 6.0));
        assert_eq!(h.machine.active_claim(), Some(claim));
        let steps = h.up(PointerButton::Primary, 10.0, Some(2));
        assert_eq!(dispatch(&steps[0]).unwrap().kind, PointerEventKind::Release);
        assert_eq!(steps[1], PointerStep::ClaimEnd { claim, cancelled: false });
        assert_eq!(steps.len(), 2);
    }

    #[test]
    fn claims_follow_the_per_thing_order() {
        let all = ClaimOffer {
            movable: true,
            movable_axes: (true, true),
            resizable: true,
            draggable: true,
            reorder_child: true,
            text_selection: true,
            pan: PanDrag { primary: true, middle: false, space: false },
        };
        let text = ClaimOffer { text_selection: true, ..ClaimOffer::default() };
        let mut h = Harness::new(Tree::new().claims(2, text).claims(1, all));
        h.down(0.0, PointerButton::Primary, 0.0, Some(5));
        h.dispatched(false);
        assert_eq!(
            h.mv(9.0, Some(5))[0],
            PointerStep::ClaimStart(Claim { kind: ClaimKind::TextSelection, thing: 2 })
        );
        h.up(PointerButton::Primary, 9.0, Some(5));

        let drag = ClaimOffer { draggable: true, reorder_child: true, ..ClaimOffer::default() };
        let mut h = Harness::new(Tree::new().claims(2, drag));
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        h.dispatched(false);
        assert_eq!(h.mv(9.0, Some(2))[0], PointerStep::ClaimStart(Claim { kind: ClaimKind::Drag, thing: 2 }));

        let mut h = Harness::new(Tree::new().claims(2, ClaimOffer { resizable: true, ..text }));
        h.out.clear();
        let hit = PressHit { target: Some(2), zone: Some(Zone::Resize), scrollbar: false };
        let press = input(PointerPhase::Down, PointerButton::Primary, 0.0, 0.0);
        h.machine.down(&press, 0.0, hit, &h.tree, false, &mut h.out);
        h.dispatched(false);
        assert_eq!(
            h.mv(9.0, Some(2))[0],
            PointerStep::ClaimStart(Claim { kind: ClaimKind::Resize, thing: 2 })
        );

        let pan = ClaimOffer {
            pan: PanDrag { primary: false, middle: false, space: true },
            ..ClaimOffer::default()
        };
        let mut h = Harness::new(Tree::new().claims(0, pan));
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        h.dispatched(false);
        h.space = true;
        assert_eq!(
            h.mv(9.0, Some(2))[0],
            PointerStep::ClaimStart(Claim { kind: ClaimKind::ScrollPan, thing: 0 })
        );
    }

    #[test]
    fn prevented_press_skips_builtins_and_claims() {
        let mover = ClaimOffer { movable: true, ..ClaimOffer::default() };
        let mut h = Harness::new(Tree::new().claims(1, mover));
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        assert!(h.dispatched(true).is_empty());
        let steps = h.mv(20.0, Some(2));
        assert_eq!(steps.len(), 1);
        let (_, builtins, _) = click_of(&h.up(PointerButton::Primary, 20.0, Some(2))).unwrap();
        assert!(!builtins);
    }

    #[test]
    fn secondary_press_queues_context_and_never_clicks() {
        let mut h = Harness::new(Tree::new());
        h.down(0.0, PointerButton::Secondary, 7.0, Some(2));
        let steps = h.dispatched(true);
        assert!(matches!(
            steps[0],
            PointerStep::FollowUp(FollowUp::Context { position, button: PointerButton::Secondary, .. })
                if position.x == 7.0
        ));
        let steps = h.up(PointerButton::Secondary, 7.0, Some(2));
        assert_eq!(dispatch(&steps[0]).unwrap().button, Some(PointerButton::Secondary));
        assert_eq!(steps.len(), 1);
    }

    #[test]
    fn back_press_queues_navigation_back_unless_prevented() {
        let mut h = Harness::new(Tree::new());
        h.down(0.0, PointerButton::Back, 0.0, Some(2));
        assert_eq!(h.dispatched(false), [PointerStep::FollowUp(FollowUp::NavigationBack)]);
        h.up(PointerButton::Back, 0.0, Some(2));
        h.down(10.0, PointerButton::Back, 0.0, Some(2));
        assert!(h.dispatched(true).is_empty());
    }

    #[test]
    fn a_second_button_goes_to_the_capture_target() {
        let mut h = Harness::new(Tree::new());
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        h.dispatched(false);
        let steps = h.down(10.0, PointerButton::Secondary, 5.0, Some(3));
        let press = dispatch(&steps[0]).unwrap();
        assert_eq!((press.target, press.button), (2, Some(PointerButton::Secondary)));
        assert!(matches!(h.dispatched(false)[0], PointerStep::FollowUp(FollowUp::Context { .. })));
        let steps = h.up(PointerButton::Secondary, 5.0, Some(3));
        assert_eq!(dispatch(&steps[0]).unwrap().target, 2);
        assert_eq!(h.machine.capture_target(), Some(2));
        assert!(h.up(PointerButton::Secondary, 5.0, Some(3)).is_empty());
        assert!(click_of(&h.up(PointerButton::Primary, 5.0, Some(2))).is_some());
    }

    #[test]
    fn disabled_press_target_drops_the_sequence() {
        let mut h = Harness::new(Tree::new());
        assert!(h.down(0.0, PointerButton::Primary, 0.0, Some(4)).is_empty());
        assert!(h.dispatched(false).is_empty());
        assert!(h.mv(30.0, Some(4)).is_empty());
        assert!(h.up(PointerButton::Primary, 30.0, Some(4)).is_empty());
    }

    #[test]
    fn enabled_ancestors_still_pan_a_dropped_sequence() {
        let pan = ClaimOffer {
            pan: PanDrag { primary: true, middle: false, space: false },
            ..ClaimOffer::default()
        };
        let mover = ClaimOffer { movable: true, ..ClaimOffer::default() };
        let mut h = Harness::new(Tree::new().claims(1, mover).claims(0, pan));
        h.down(0.0, PointerButton::Primary, 0.0, Some(4));
        let steps = h.mv(30.0, Some(4));
        let claim = Claim { kind: ClaimKind::ScrollPan, thing: 0 };
        assert_eq!(steps[0], PointerStep::ClaimStart(claim));
        assert!(matches!(steps[1], PointerStep::ClaimMove { .. }));
        assert_eq!(steps.len(), 2);
        assert_eq!(
            h.up(PointerButton::Primary, 30.0, Some(4)),
            [PointerStep::ClaimEnd { claim, cancelled: false }]
        );
    }

    #[test]
    fn middle_and_space_pans_claim_at_once() {
        let pan = ClaimOffer {
            pan: PanDrag { primary: false, middle: true, space: true },
            ..ClaimOffer::default()
        };
        let mut h = Harness::new(Tree::new().claims(1, pan));
        let claim = Claim { kind: ClaimKind::ScrollPan, thing: 1 };
        assert_eq!(h.down(0.0, PointerButton::Middle, 0.0, Some(2)), [PointerStep::ClaimStart(claim)]);
        assert!(h.dispatched(false).is_empty());
        assert_eq!(h.machine.capture_target(), None);
        let steps = h.mv(1.0, Some(2));
        assert!(matches!(steps.as_slice(), [PointerStep::ClaimMove { .. }]));
        assert_eq!(
            h.up(PointerButton::Middle, 1.0, Some(2)),
            [PointerStep::ClaimEnd { claim, cancelled: false }]
        );
        h.space = true;
        assert_eq!(h.down(1000.0, PointerButton::Primary, 0.0, Some(2)), [PointerStep::ClaimStart(claim)]);
        assert_eq!(
            h.up(PointerButton::Primary, 0.0, Some(2)),
            [PointerStep::ClaimEnd { claim, cancelled: false }]
        );

        let inner = ClaimOffer {
            pan: PanDrag { primary: true, middle: false, space: false },
            ..ClaimOffer::default()
        };
        let mut h = Harness::new(Tree::new().claims(1, pan).claims(2, inner));
        let steps = h.down(0.0, PointerButton::Middle, 0.0, Some(5));
        assert_eq!(dispatch(&steps[0]).unwrap().kind, PointerEventKind::Press);
    }

    #[test]
    fn cancel_releases_to_a_receiving_ancestor() {
        let mover = ClaimOffer { movable: true, ..ClaimOffer::default() };
        let mut h = Harness::new(Tree::new().claims(2, mover));
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        h.dispatched(false);
        h.mv(10.0, Some(2));
        h.tree.nodes[2].enabled = false;
        h.out.clear();
        h.machine.cancel(CancelCause::CaptureLost, &h.tree, &mut h.out);
        let release = dispatch(&h.out[0]).unwrap();
        assert_eq!(
            (release.target, release.cancelled, release.moved, release.delta.x),
            (1, true, true, 10.0)
        );
        let claim = Claim { kind: ClaimKind::Move, thing: 2 };
        assert_eq!(h.out[1], PointerStep::ClaimEnd { claim, cancelled: true });
        assert!(h.up(PointerButton::Primary, 10.0, Some(2)).is_empty());
    }

    #[test]
    fn shell_cancel_by_input() {
        let mut h = Harness::new(Tree::new());
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        h.dispatched(false);
        h.out.clear();
        let cancel = input(PointerPhase::Cancel, PointerButton::Primary, 0.0, 0.0);
        h.machine.input(&cancel, 5.0, PressHit::thing(None), &h.tree, false, &mut h.out);
        assert!(dispatch(&h.out[0]).unwrap().cancelled);
        assert!(click_of(&h.out).is_none());
    }

    #[test]
    fn escape_ends_the_gesture_not_the_press() {
        let mover = ClaimOffer { movable: true, ..ClaimOffer::default() };
        let mut h = Harness::new(Tree::new().claims(2, mover));
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        h.dispatched(false);
        h.out.clear();
        assert!(!h.machine.escape(&mut h.out));
        h.mv(10.0, Some(2));
        h.out.clear();
        assert!(h.machine.escape(&mut h.out));
        let claim = Claim { kind: ClaimKind::Move, thing: 2 };
        assert_eq!(h.out, [PointerStep::ClaimEnd { claim, cancelled: true }]);
        assert!(!h.machine.escape(&mut h.out));
        let steps = h.mv(20.0, Some(2));
        assert_eq!(steps.len(), 1);
        let steps = h.up(PointerButton::Primary, 20.0, Some(2));
        assert_eq!(steps.len(), 1);
    }

    #[test]
    fn scrollbar_press_claims_without_focus() {
        let mut h = Harness::new(Tree::new());
        h.out.clear();
        let hit = PressHit { target: Some(1), zone: None, scrollbar: true };
        let press = input(PointerPhase::Down, PointerButton::Primary, 0.0, 0.0);
        h.machine.down(&press, 0.0, hit, &h.tree, false, &mut h.out);
        assert_eq!(dispatch(&h.out[0]).unwrap().target, 1);
        assert_eq!(
            h.dispatched(false),
            [PointerStep::ClaimStart(Claim { kind: ClaimKind::Scrollbar, thing: 1 })]
        );
        let steps = h.up(PointerButton::Primary, 0.0, Some(1));
        assert!(click_of(&steps).is_none());
    }

    #[test]
    fn hover_moves_go_to_the_nearest_enabled_thing() {
        let mut h = Harness::new(Tree::new());
        let steps = h.mv(5.0, Some(4));
        let event = dispatch(&steps[0]).unwrap();
        assert_eq!((event.target, event.over, event.delta.x, event.pressure), (1, Some(4), 0.0, 0.0));
        let event = dispatch(&h.mv(8.0, Some(2))[0]).unwrap();
        assert_eq!(event.delta.x, 3.0);
        assert!(h.mv(9.0, None).is_empty());
        assert_eq!(h.machine.position(), Some(Point { x: 9.0, y: 0.0 }));
        h.machine.leave();
        assert_eq!(h.machine.position(), None);
    }

    #[test]
    fn a_touch_during_a_mouse_press_and_foreign_pointers_are_ignored() {
        let mut h = Harness::new(Tree::new());
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
        let mut touch = input(PointerPhase::Down, PointerButton::Primary, 0.0, 0.0);
        touch.pointer_type = PointerType::Touch;
        touch.pointer = 5;
        h.out.clear();
        h.machine.down(&touch, 0.0, PressHit::thing(Some(3)), &h.tree, false, &mut h.out);
        assert!(h.out.is_empty());
        let mut other = mv(50.0, 0.0);
        other.pointer = 9;
        h.out.clear();
        h.machine.moved(&other, Some(3), &h.tree, false, &mut h.out);
        assert!(h.out.is_empty());
        assert!(h.down(1.0, PointerButton::Primary, 0.0, Some(3)).is_empty());
        assert!(h.up(PointerButton::Middle, 0.0, Some(3)).is_empty());
    }

    #[test]
    fn hover_transitions_order_leaves_and_enters() {
        let tree = Tree::new();
        let mut hover = HoverTracker::new();
        let (mut leaves, mut enters) = (Vec::new(), Vec::new());
        hover.update(Some(5), true, &tree, &mut leaves, &mut enters);
        assert_eq!(enters, [0, 1, 2, 5]);
        assert!(leaves.is_empty());
        let (mut leaves, mut enters) = (Vec::new(), Vec::new());
        hover.update(Some(4), true, &tree, &mut leaves, &mut enters);
        assert_eq!(leaves, [5, 2]);
        assert!(enters.is_empty());
        assert!(hover.is_hovered(1) && !hover.is_hovered(4));
        let (mut leaves, mut enters) = (Vec::new(), Vec::new());
        hover.update(Some(3), false, &tree, &mut leaves, &mut enters);
        assert_eq!(leaves, [1, 0]);
        assert!(enters.is_empty());
    }

    #[test]
    fn common_ancestor_needs_a_shared_layer() {
        let mut tree = Tree::new();
        tree.nodes.push(Node {
            parent: None,
            enabled: true,
            mounted: true,
            claims: ClaimOffer::default(),
            scrolls: (false, false),
        });
        assert_eq!(common_ancestor(&tree, 5, 4), Some(1));
        assert_eq!(common_ancestor(&tree, 2, 5), Some(2));
        assert_eq!(common_ancestor(&tree, 5, 6), None);
    }

    fn touch(kind: PointerPhase, pointer: u64, x: f32, y: f32) -> PointerInput {
        PointerInput {
            kind,
            pointer,
            pointer_type: PointerType::Touch,
            button: Some(PointerButton::Primary),
            buttons: if kind == PointerPhase::Up { Vec::new() } else { vec![PointerButton::Primary] },
            position: Point { x, y },
            pressure: 1.0,
            modifiers: Modifiers::default(),
        }
    }

    impl Harness {
        fn touch(
            &mut self,
            kind: PointerPhase,
            pointer: u64,
            x: f32,
            y: f32,
            hit: Option<u32>,
        ) -> Vec<PointerStep<u32>> {
            self.out.clear();
            let i = touch(kind, pointer, x, y);
            self.machine.input(&i, 0.0, PressHit::thing(hit), &self.tree, false, &mut self.out);
            if kind == PointerPhase::Down {
                self.machine.press_dispatched(false, &mut self.out);
            }
            self.out.clone()
        }
    }

    fn kinds(steps: &[PointerStep<u32>]) -> Vec<String> {
        steps
            .iter()
            .map(|s| match s {
                PointerStep::Dispatch(e) => {
                    format!("{:?}{}", e.kind, if e.cancelled { " cancelled" } else { "" })
                }
                PointerStep::PressBuiltins { .. } => "PressBuiltins".into(),
                PointerStep::FollowUp(FollowUp::Tap { builtins, .. }) => {
                    format!("FollowUp Tap builtins {builtins}")
                }
                PointerStep::FollowUp(FollowUp::Click { .. }) => "FollowUp Click".into(),
                PointerStep::FollowUp(other) => format!("FollowUp {other:?}"),
                PointerStep::ClaimStart(c) => format!("ClaimStart {:?} {}", c.kind, c.thing),
                PointerStep::ClaimMove { .. } => "ClaimMove".into(),
                PointerStep::ClaimEnd { claim, cancelled } => {
                    format!("ClaimEnd {:?} {cancelled}", claim.kind)
                }
            })
            .collect()
    }

    #[test]
    fn a_touch_contact_presses_at_once_and_ends_with_release_tap_and_click() {
        let mut h = Harness::new(Tree::new());
        assert_eq!(
            kinds(&h.touch(PointerPhase::Down, 7, 1.0, 1.0, Some(2))),
            ["Press"],
            "no built-ins at the press"
        );
        assert_eq!(
            kinds(&h.touch(PointerPhase::Move, 7, 6.0, 1.0, Some(2))),
            ["Move"],
            "within the touch SLOP"
        );
        assert_eq!(
            kinds(&h.touch(PointerPhase::Up, 7, 6.0, 1.0, Some(2))),
            ["Release", "FollowUp Tap builtins true", "FollowUp Click"]
        );
        assert!(h.touch(PointerPhase::Move, 8, 9.0, 9.0, Some(3)).is_empty(), "touch never hovers");
    }

    #[test]
    fn a_touch_drag_pans_the_scroller_the_wheel_would_take_and_cancels_the_press() {
        let mut h = Harness::new(Tree::new().scrolls(1, false, true));
        h.touch(PointerPhase::Down, 7, 1.0, 30.0, Some(2));
        assert_eq!(
            kinds(&h.touch(PointerPhase::Move, 7, 2.0, 18.0, Some(2))),
            ["ClaimStart ScrollPan 1", "Release cancelled", "ClaimMove"]
        );
        assert_eq!(
            kinds(&h.touch(PointerPhase::Move, 7, 2.0, 10.0, Some(2))),
            ["ClaimMove"],
            "no more pointer events"
        );
        assert_eq!(kinds(&h.touch(PointerPhase::Up, 7, 2.0, 10.0, Some(2))), ["ClaimEnd ScrollPan false"]);
        // Sideways, nothing scrolls that way: no claim, and the contact still taps.
        h.touch(PointerPhase::Down, 9, 1.0, 30.0, Some(2));
        assert_eq!(kinds(&h.touch(PointerPhase::Move, 9, 20.0, 31.0, Some(2))), ["Move"]);
    }

    #[test]
    fn a_second_touch_contact_cancels_the_first_press() {
        let mut h = Harness::new(Tree::new().scrolls(1, false, true));
        h.touch(PointerPhase::Down, 7, 1.0, 30.0, Some(2));
        assert_eq!(kinds(&h.touch(PointerPhase::Down, 8, 40.0, 30.0, Some(2))), ["Release cancelled"]);
        assert!(h.touch(PointerPhase::Down, 9, 60.0, 30.0, Some(2)).is_empty(), "a third contact is ignored");
        assert!(h.touch(PointerPhase::Move, 7, 1.0, 5.0, Some(2)).is_empty());
        assert!(h.touch(PointerPhase::Up, 7, 1.0, 5.0, Some(2)).is_empty(), "no tap or click");
        h.touch(PointerPhase::Up, 8, 40.0, 30.0, Some(2));
        h.touch(PointerPhase::Up, 9, 60.0, 30.0, Some(2));
        assert_eq!(
            kinds(&h.touch(PointerPhase::Down, 10, 1.0, 1.0, Some(2))),
            ["Press"],
            "a new sequence starts"
        );
    }

    #[test]
    fn a_touch_claims_a_single_axis_movable_only_along_its_axis() {
        let sideways = ClaimOffer { movable: true, movable_axes: (true, false), ..ClaimOffer::default() };
        let mut h = Harness::new(Tree::new().claims(2, sideways));
        h.touch(PointerPhase::Down, 7, 1.0, 1.0, Some(2));
        assert_eq!(kinds(&h.touch(PointerPhase::Move, 7, 2.0, 20.0, Some(2))), ["Move"], "a vertical drag");
        h.touch(PointerPhase::Up, 7, 2.0, 20.0, Some(2));
        h.touch(PointerPhase::Down, 8, 1.0, 1.0, Some(2));
        assert_eq!(
            kinds(&h.touch(PointerPhase::Move, 8, 20.0, 2.0, Some(2))),
            ["ClaimStart Move 2", "ClaimMove", "Move"]
        );
    }
}
