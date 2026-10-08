//! The primary-pointer gesture machine for mouse and pen (spec 06 §5.1–
//! §5.7, §5.11) and hover transitions (§4.13).
//!
//! The runtime hit-tests, dispatches and runs built-ins; the machine decides
//! targets, payloads, capture, SLOP, claims, cancellation and the follow-up
//! tasks. For each pointer input the runtime calls one method and performs
//! the returned `PointerStep`s in order. After dispatching a new sequence's
//! press it calls `press_dispatched` with whether a handler ran `prevent`.
//!
//! Positions and deltas are viewport space (logical window px). Touch is
//! not handled here: `down`, `moved`, `up` ignore touch inputs.

use desen_frame::{Modifiers, Point, PointerButton, PointerInput, PointerPhase, PointerType};

use super::constants::{SLOP_MOUSE_SCREEN_PX, effective_multi_click};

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

/// A resize or rotate zone hit at press time (schema/03 M1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zone {
    Resize,
    Rotate,
}

/// The hit-test result of a press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PressHit<I> {
    /// The hit target; `None` when nothing is hit.
    pub target: Option<I>,
    /// The target's resize or rotate zone under the pointer.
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
    press_target: Option<I>,
    /// The capture target; `None` for a dropped sequence.
    capture: Option<I>,
    last_move_point: Point,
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
    claim: Option<Claim<I>>,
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

/// The mouse and pen gesture machine.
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
        self.sequence.as_ref().and_then(|s| if s.immediate { None } else { s.capture })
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

    fn slop_squared(&self) -> f32 {
        let slop = SLOP_MOUSE_SCREEN_PX / self.density;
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
            return;
        }
        self.position = Some(input.position);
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
            press_target: Some(target),
            capture: None,
            last_move_point: input.position,
            last_claim_point: input.position,
            count,
            modifiers: input.modifiers,
            zone: hit.zone,
            scrollbar: hit.scrollbar,
            prevented: false,
            immediate: false,
            moved: false,
            claim: None,
            claim_ended: false,
            extra_buttons: 0,
        };
        let immediate_entry: Option<fn(PanDrag) -> bool> = match button {
            PointerButton::Middle => Some(|pan| pan.middle),
            PointerButton::Primary if space_held => Some(|pan| pan.space),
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
        let count = match self.last_press {
            Some(last)
                if last.pointer_type == input.pointer_type
                    && t - last.t <= interval
                    && t >= last.t
                    && distance_squared(last.position, input.position) <= self.slop_squared() =>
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
                } else {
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
        if input.pointer_type == PointerType::Touch {
            return;
        }
        self.position = Some(input.position);
        let slop_squared = self.slop_squared();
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
        if !seq.moved && distance_squared(input.position, seq.press_point) > slop_squared {
            seq.moved = true;
            if seq.claim.is_none() && !seq.prevented {
                seq.claim = decide_claim(tree, seq, space_held);
                if let Some(claim) = seq.claim {
                    out.push(PointerStep::ClaimStart(claim));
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
        self.last_hover_point = Some(input.position);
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
        if input.pointer_type == PointerType::Touch {
            return;
        }
        self.position = Some(input.position);
        self.last_hover_point = Some(input.position);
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
        if seq.immediate || seq.claim.is_some() || button != PointerButton::Primary || seq.capture.is_none() {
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

/// The claim decision at the first SLOP crossing (06 §5.6 item 2), walking
/// up from the press target. Only enabled things claim; a dropped sequence
/// (disabled press target) can still be claimed for a scroll pan.
fn decide_claim<T: PointerTree>(tree: &T, seq: &Sequence<T::Id>, space_held: bool) -> Option<Claim<T::Id>> {
    let primary = match seq.button {
        PointerButton::Primary => true,
        PointerButton::Middle => false,
        _ => return None,
    };
    let dropped = seq.capture.is_none();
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
                        None => {}
                    }
                }
                if offer.movable {
                    return claim(ClaimKind::Move);
                }
                if offer.draggable {
                    return claim(ClaimKind::Drag);
                }
                if offer.reorder_child {
                    return claim(ClaimKind::Reorder);
                }
                if offer.text_selection {
                    return claim(ClaimKind::TextSelection);
                }
            }
            let pans =
                if primary { offer.pan.primary || (space_held && offer.pan.space) } else { offer.pan.middle };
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
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    struct Node {
        parent: Option<u32>,
        enabled: bool,
        mounted: bool,
        claims: ClaimOffer,
    }

    /// 0 root; 1 panel (in 0); 2 button (in 1); 3 other (in 0);
    /// 4 disabled (in 1); 5 label (in 2).
    struct Tree {
        nodes: Vec<Node>,
    }

    impl Tree {
        fn new() -> Self {
            let node = |parent| Node { parent, enabled: true, mounted: true, claims: ClaimOffer::default() };
            let mut nodes =
                vec![node(None), node(Some(0)), node(Some(1)), node(Some(0)), node(Some(1)), node(Some(2))];
            nodes[4].enabled = false;
            Tree { nodes }
        }

        fn claims(mut self, id: u32, claims: ClaimOffer) -> Self {
            self.nodes[id as usize].claims = claims;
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
    fn touch_and_foreign_pointers_are_ignored() {
        let mut h = Harness::new(Tree::new());
        let mut touch = input(PointerPhase::Down, PointerButton::Primary, 0.0, 0.0);
        touch.pointer_type = PointerType::Touch;
        h.machine.down(&touch, 0.0, PressHit::thing(Some(2)), &h.tree, false, &mut h.out);
        assert!(h.out.is_empty());
        h.down(0.0, PointerButton::Primary, 0.0, Some(2));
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
        tree.nodes.push(Node { parent: None, enabled: true, mounted: true, claims: ClaimOffer::default() });
        assert_eq!(common_ancestor(&tree, 5, 4), Some(1));
        assert_eq!(common_ancestor(&tree, 2, 5), Some(2));
        assert_eq!(common_ancestor(&tree, 5, 6), None);
    }
}
