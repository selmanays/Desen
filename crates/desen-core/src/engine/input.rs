//! Input routing (spec 06 §4–§9, schema/03): each input message is a task
//! that dispatches its events through the program and runs the engine's
//! built-ins with the interaction components: the pointer gesture machine
//! and hover, keys and the built-in key chain, focus, wheel scrolling and
//! zoom, and the focused text input's editing model.
//!
//! Hit-testing uses the last painted geometry (06 §4.2 item 6); nothing
//! here lays out. Scroll changes and the text-input session reach the
//! pipeline and the shell after the task.

mod drag;
mod drag_export;
mod scroll_motion;
mod selected_text;
mod selection;
mod touch;
mod window_text;

mod accessible_name;

use touch::TouchRotation;

use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use desen_frame::{
    AssistAction, AssistInput, ClipboardCommand, ClipboardInput, Cursor, EditCommand, EditMenuKind,
    EnvironmentUpdate, EnvironmentValues, GestureInput, GestureKind, GesturePhase, InputKind, InputResult,
    KeyInput, KeyPhase, Modality, Modifiers, Os, Point, PointerButton, PointerInput, PointerPhase,
    PointerType, Request, TextEvent, TextInputPhase, TextRange, WheelInput,
};

use crate::base::hash::WordMap;
use crate::diag::Diagnostic;
use crate::interaction::constants::{
    MOVE_KEY_STEP_PX, MOVE_KEY_STEP_SHIFT_PX, ROTATE_SHIFT_SNAP_DEG, SLOP_TOUCH_SCREEN_PX, TYPEAHEAD_RESET_MS,
};
use crate::interaction::focus::{
    ClosedScope, Focus, FocusScope, FocusTarget, FocusTree, TaskModality, contains, nav_key, press_focus,
};
use crate::interaction::is_apple;
use crate::interaction::keys::{
    ActivationPress, activation_press, clipboard_command, history_command, sets_keyboard_modality,
    tab_direction,
};
use crate::interaction::pointer::{
    CancelCause, ClaimKind, ClaimOffer, FollowUp, HoverTracker, PointerEvent, PointerEventKind,
    PointerMachine, PointerStep, PointerTree, PressHit, Zone,
};
use crate::interaction::scroll::{
    PinchOutcome, PinchRouter, ScrollAxis, ScrollTree, WheelOutcome, WheelRouter, scroll_key,
    scroll_key_target, scrollbars, thumb_drag_offset, track_press_offset, wheel_delta_px,
};
use crate::interaction::text_edit::{
    Commit, CommitCause, EditOutcome, InputConfig, SessionFields, TextInput, TextLayoutQuery,
};
use crate::layout;
use crate::leaf;
use crate::paint::Point64;
use crate::runtime::{BindSource, HistoryInput};
use crate::schema::Leaf;
use crate::text::input::InputGeometry;
use crate::text::paragraph::{Paragraph, TextBox};
use crate::text::segment::EngineUnicode;
use crate::value::Value;

use super::draw::Editing;
use super::facts;
use super::pipeline::{Pipeline, Scrolled, number, point_value, record};
use super::program::{Event, Field, Outcome, Payload, PayloadCall, Program, QueuedEvent, TaskKind};
use super::resizing::{self, HandleZone, ResizeZone};
use super::scene::ThingId;
use super::scene::{GeometryError, Space};
use super::text::paragraph_kind;
use super::tree::{Sourced, Tree};

const UNICODE: EngineUnicode = EngineUnicode;

/// A follow-up task (07 §3.3, 06 §4.9 item 6).
#[derive(Debug, Clone, PartialEq)]
enum Next {
    NavigationBack,
    Pointer(FollowUp<ThingId>),
    DoubleClick(PointerEvent<ThingId>),
    Context {
        position: Point,
        button: PointerButton,
        pointer_type: PointerType,
        modifiers: Modifiers,
        kind: EditMenuKind,
        /// The target of the touch gesture this context follows (a
        /// `long-press`, or a `tap` on the selected range): the context goes
        /// to it, not hit-tested again (06 §5.2). None for a secondary
        /// press, whose context is hit-tested again (06 §5.1 item 5).
        origin: Option<ThingId>,
    },
    /// Enter or Space activation: a keyboard `click` (06 §6.7, P1).
    KeyClick {
        target: ThingId,
        modifiers: Modifiers,
    },
}

/// The edit menu the shell was last asked to show (09 §5.10). A Select All
/// chosen from it names its token, which holds while its input keeps the
/// focus it had when the menu was asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ShownMenu {
    target: ThingId,
    token: u64,
    kind: EditMenuKind,
    position: Point,
    focus_revision: u64,
    window_selection: bool,
    selection_lease: Option<u64>,
}

/// A point on a scroller's scrollbar hit strip (06 §4.12 item 2, S12).
#[derive(Debug, Clone, Copy, PartialEq)]
struct BarHit {
    scroller: ThingId,
    vertical: bool,
    on_thumb: bool,
    /// The point along the bar's axis, in the scroller's local px.
    along: f64,
}

/// A running thumb drag: where the offset started.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BarDrag {
    scroller: ThingId,
    vertical: bool,
    start: layout::Point,
}

/// A move reports offsets against the starting boxes, never against the
/// geometry the design has since written (schema/03 M1).
#[derive(Debug, Clone)]
struct Moving {
    thing: ThingId,
    axis: ScrollAxis,
    start: layout::Rect,
    bounds: Option<layout::Rect>,
    motion: PointerMotion,
    offset: layout::Point,
    center: layout::Point,
    key: Option<String>,
}

/// Motion accumulated against actual cameras, shared by move and resize.
#[derive(Debug, Clone)]
struct PointerMotion {
    raw: layout::Point,
    scrolls: Vec<(ThingId, (layout::Point, f64))>,
    last_pointer: Point,
}

#[derive(Debug, Clone)]
struct Rotating {
    thing: ThingId,
    pivot: layout::Point,
    x: layout::Point,
    y: layout::Point,
    last: f64,
    raw: f64,
    angle: f64,
    pointer: bool,
}

#[derive(Debug, Clone)]
struct Resizing {
    thing: ThingId,
    zone: ResizeZone,
    start: layout::Rect,
    proportional: bool,
    motion: PointerMotion,
    offset: layout::Point,
}

/// Fresh capabilities include activation by the press before SLOP (07 §4.1).
struct Claims<'a> {
    tree: Tree<'a>,
    movable: BTreeMap<ThingId, bool>,
    resizable: BTreeMap<ThingId, bool>,
    draggable: BTreeMap<ThingId, bool>,
    reorder: BTreeMap<ThingId, bool>,
}

impl PointerTree for Claims<'_> {
    type Id = ThingId;
    fn parent(&self, id: ThingId) -> Option<ThingId> {
        PointerTree::parent(&self.tree, id)
    }
    fn mounted(&self, id: ThingId) -> bool {
        self.tree.mounted(id)
    }
    fn enabled(&self, id: ThingId) -> bool {
        self.tree.enabled(id)
    }
    fn can_receive(&self, id: ThingId) -> bool {
        self.tree.can_receive(id)
    }
    fn claims(&self, id: ThingId) -> ClaimOffer {
        let mut offer = self.tree.claims(id);
        offer.movable = self.movable.get(&id).copied().unwrap_or(offer.movable);
        offer.resizable = self.resizable.get(&id).copied().unwrap_or(offer.resizable);
        offer.draggable = self.draggable.get(&id).copied().unwrap_or(offer.draggable);
        offer.reorder_child = self.reorder.get(&id).copied().unwrap_or(offer.reorder_child);
        offer
    }
    fn touch_pan(&self, from: ThingId, direction: Point) -> Option<ThingId> {
        self.tree.touch_pan(from, direction)
    }
}

/// The real pointer activation that issued a deferred focus action.
#[derive(Debug, Clone, Copy)]
pub(super) enum FocusActivation {
    Input { id: u64, window: u64 },
    TouchPress(u64),
}

#[derive(Debug)]
struct TextPress {
    pointer: u64,
    input: u64,
    focus: Option<(ThingId, u64)>,
}

/// One endpoint captured by the pointer machine's text-selection claim.
#[derive(Debug)]
struct TextHandleDrag {
    thing: ThingId,
    anchor: Option<usize>,
    offset: Point,
    pointer: PointerInput,
}

#[derive(Debug)]
pub(super) struct PendingFocus {
    request: crate::runtime::FocusRequest,
    activation: Option<FocusActivation>,
}

/// What a task hands back to the engine besides the program's own work.
#[derive(Debug, Default)]
pub(super) struct TaskOut {
    pub focus: Vec<crate::runtime::FocusRequest>,
    pub focus_activation: Option<FocusActivation>,
    pub requests: Vec<Request>,
    /// New engine-held scroll offsets and zooms (S4, S6).
    pub scrolls: Vec<Scrolled>,
    pub drag_projection: Option<Option<super::pipeline::DragProjection>>,
    pub overscrolls: Vec<super::pipeline::Overscrolled>,
    /// Direct manipulation keeps its camera through this task's layout.
    pub anchoring_skips: Vec<ThingId>,
    /// The scroller whose scrollbar hit strip is under the pointer, when a
    /// pointer input moved it (S12 `auto` shows the bar there).
    pub strip: Option<Option<ThingId>>,
    /// A handler, `prevent` or a built-in used the input (06 §9.5).
    pub consumed: bool,
    pub native_drag_ready: bool,
    pub kind: Option<TaskKind>,
    pub propagation: Outcome,
    pub builtins: bool,
    pub deferred_data: Vec<desen_frame::DataReply>,
    /// A text press/tap, with the focus revision at its real activation.
    pub text_input: Option<(ThingId, u64)>,
    pub diagnostics: Vec<Diagnostic>,
}

/// The readouts input routing maintains, as last written.
#[derive(Debug, Default)]
struct Written {
    scroll_active: Vec<ThingId>,
    scroll_momentum: Option<ThingId>,
    hovered: Vec<ThingId>,
    captured: Vec<ThingId>,
    pressed: Vec<ThingId>,
    focus_within: Vec<ThingId>,
    focused: Option<ThingId>,
    focused_run: Option<(ThingId, usize)>,
    focus_visible: Option<ThingId>,
    editing: Option<ThingId>,
}

#[cfg(test)]
thread_local! {
    static FOCUS_OBSERVATION_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn take_focus_observation_work() -> usize {
    FOCUS_OBSERVATION_WORK.with(|work| work.replace(0))
}

/// The engine's interaction state.
pub(super) struct InputState {
    selection: selection::Selection,
    pointer: PointerMachine<ThingId>,
    hover: HoverTracker<ThingId>,
    pub focus: Focus<ThingId>,
    assistive_cursor: Option<ThingId>,
    pub(crate) window: super::window_focus::Context,
    focus_revision: u64,
    focus_chain: Vec<(ThingId, Option<FocusScope<ThingId>>)>,
    foreign_focus_members: BTreeMap<ThingId, super::window_focus::Target>,
    destination_root: Option<ThingId>,
    destination_focus: BTreeMap<ThingId, Option<FocusTarget<ThingId>>>,
    focus_shown: WordMap<ThingId, bool>,
    focus_values: BTreeMap<ThingId, bool>,
    focus_observed: Option<u64>,
    pub(super) focus_requests: Vec<PendingFocus>,
    /// A touch press's resolved focus, until its unclaimed tap or cancellation.
    text_press: Option<TextPress>,
    /// Completed contacts in this tick: press id → (release id, window epoch).
    text_releases: WordMap<u64, (u64, u64)>,
    window_revision: u64,
    /// Actual activations completed in this tick, checked after its frame.
    text_activations: WordMap<u64, (ThingId, u64)>,
    typeahead: BTreeMap<ThingId, (String, f64)>,
    focus_modality: TaskModality,
    wheel: WheelRouter<ThingId>,
    pinch: PinchRouter<ThingId>,
    scroll_motion: scroll_motion::ScrollMotion,
    /// The editing models of text inputs that have had focus, while they
    /// stay mounted (the last selection returns with focus, I3).
    texts: BTreeMap<ThingId, TextInput>,
    /// The focused input's own scroll (I9), in its content px.
    text_scroll: Point64,
    touch_handles: Option<ThingId>,
    text_handle_drag: Option<TextHandleDrag>,
    /// One real selected-input press, until its claim, click or cancellation.
    selected_text_press: Option<selected_text::SelectedTextPress>,
    /// TX13's one active native position owner, absent for ordinary idle trees.
    window_text: Option<Box<window_text::State>>,
    /// Space activation is armed on this thing (06 §6.7 item 3).
    space_armed: Option<ThingId>,
    /// The pointer's position in viewport px while it is in the window.
    pub position: Option<Point>,
    /// Its last known position, which stays when it leaves the window;
    /// `None` until it first has one (a paste's position, M4).
    last_position: Option<Point>,
    /// Its movement at the last pointer input.
    delta: Point,
    /// The deepest thing hit at the pointer after the last hover update.
    hit: Option<ThingId>,
    queue: VecDeque<Next>,
    /// The press whose leave commit already ran before its dispatch
    /// (06 §9.3 item 4): its focus move commits nothing again.
    committed: Option<ThingId>,
    /// The touch contacts down, in the order they began, at their last
    /// positions (06 §5.8 item 4).
    touches: Vec<(u64, Point)>,
    /// The first two contacts' reference distance, and whether their pinch
    /// has started: the distance when the second began, then at `start`.
    touch_pinch: Option<(f32, bool)>,
    touch_rotation: Option<TouchRotation>,
    rotation_target: Option<ThingId>,
    rotation_value: Option<(f32, Point)>,
    bar_drag: Option<BarDrag>,
    external_drop: drag::ExternalDrop,
    internal_drag: Option<Box<drag::InternalDrag>>,
    drag_press: Option<(u64, u64)>,
    pressed_drag: Option<Box<drag::PressedDrag>>,
    moving: Option<Moving>,
    resizing: Option<Resizing>,
    rotating: Option<Rotating>,
    press_zone: Option<(ThingId, HandleZone)>,
    press_position: Option<Point>,
    /// Autoscroll's synthetic move runs on its newly laid-out geometry.
    scroll_move: bool,
    /// A focus move the next layout shows (06 §7.8).
    reveal: Option<FocusTarget<ThingId>>,
    /// The last pointer input, for synthetic moves.
    pointer_input: Option<PointerInput>,
    /// When the text autoscroll last ran.
    autoscroll_at: Option<f64>,
    /// The edit menu the shell shows (09 §5.10).
    menu: Option<ShownMenu>,
    /// The last edit menu's token; each request takes the next one.
    menu_token: u64,
    /// The menu's input held focus when the menu was last checked.
    focused_at_menu: Option<ThingId>,
    written: Written,
}

impl InputState {
    pub fn new(env: &EnvironmentValues) -> Self {
        InputState {
            selection: selection::Selection::default(),
            pointer: PointerMachine::new(env.density, env.multi_click),
            hover: HoverTracker::new(),
            focus: Focus::new(),
            assistive_cursor: None,
            window: Default::default(),
            focus_revision: 0,
            focus_chain: Vec::new(),
            foreign_focus_members: BTreeMap::new(),
            destination_root: None,
            destination_focus: BTreeMap::new(),
            focus_shown: WordMap::default(),
            focus_values: BTreeMap::new(),
            focus_observed: None,
            focus_requests: Vec::new(),
            text_press: None,
            text_releases: WordMap::default(),
            window_revision: 0,
            text_activations: WordMap::default(),
            typeahead: BTreeMap::new(),
            focus_modality: task_modality(env.modality),
            wheel: WheelRouter::new(),
            pinch: PinchRouter::new(),
            scroll_motion: Default::default(),
            texts: BTreeMap::new(),
            text_scroll: Point64::default(),
            touch_handles: None,
            text_handle_drag: None,
            selected_text_press: None,
            window_text: None,
            space_armed: None,
            position: None,
            last_position: None,
            delta: Point { x: 0.0, y: 0.0 },
            hit: None,
            queue: VecDeque::new(),
            committed: None,
            touches: Vec::new(),
            touch_pinch: None,
            touch_rotation: None,
            rotation_target: None,
            rotation_value: None,
            bar_drag: None,
            external_drop: drag::ExternalDrop::default(),
            internal_drag: None,
            drag_press: None,
            pressed_drag: None,
            moving: None,
            resizing: None,
            rotating: None,
            press_zone: None,
            press_position: None,
            scroll_move: false,
            reveal: None,
            pointer_input: None,
            autoscroll_at: None,
            menu: None,
            menu_token: 0,
            focused_at_menu: None,
            written: Written::default(),
        }
    }

    /// An environment change the components read.
    pub fn environment(&mut self, env: &EnvironmentValues) {
        self.pointer.set_density(env.density);
        self.pointer.set_multi_click(env.multi_click);
    }

    pub(super) fn launch_modality(&mut self, modality: Modality) {
        self.focus_modality = task_modality(modality);
    }
}

/// Everything a task step reaches.
pub(super) struct Cx<'a, 'scope> {
    pub program: &'a mut dyn Program,
    pub pipeline: &'a Pipeline,
    pub env: &'a EnvironmentValues,
    pub t: f64,
    pub out: &'a mut TaskOut,
    pub boundary: Option<&'a mut (dyn super::input_boundary::InputBoundary + 'scope)>,
}

impl Cx<'_, '_> {
    fn tree(&self) -> Tree<'_> {
        Tree::new(self.pipeline)
    }

    fn dispatch(&mut self, target: ThingId, event: &Event, payload: &Payload) -> Outcome {
        self.dispatch_input(target, event, payload, None)
    }

    fn dispatch_keyboard(
        &mut self,
        target: ThingId,
        event: &Event,
        payload: &Payload,
        typing: bool,
    ) -> Outcome {
        self.dispatch_input(target, event, payload, Some(typing))
    }

    fn dispatch_input(
        &mut self,
        target: ThingId,
        event: &Event,
        payload: &Payload,
        typing: Option<bool>,
    ) -> Outcome {
        use super::input_boundary::merge;
        use crate::runtime::DispatchPhase;
        let mut outcome = self.boundary.as_mut().map_or(Outcome::default(), |boundary| {
            boundary.phase(DispatchPhase::Capture, event, payload, typing)
        });
        if self.boundary.as_ref().is_some_and(|boundary| !boundary.active()) {
            outcome.stopped = true;
        }
        if !outcome.stopped {
            let child = if let Some(typing) = typing {
                self.program.dispatch_keyboard(&self.pipeline.geometry(), target, event, payload, typing)
            } else {
                self.program.dispatch(&self.pipeline.geometry(), target, event, payload)
            };
            outcome = merge(outcome, child);
            if !outcome.stopped {
                outcome = merge(
                    outcome,
                    self.boundary.as_mut().map_or(Outcome::default(), |boundary| {
                        boundary.phase(DispatchPhase::Bubble, event, payload, typing)
                    }),
                );
            }
        }
        self.out.consumed |= outcome.consumed;
        self.out.propagation = merge(self.out.propagation, outcome);
        outcome
    }

    /// Queues an ontology event a built-in raises (06 §4.8 item 2).
    fn enqueue(&mut self, target: ThingId, event: &Event, payload: &Payload, ended: bool) {
        self.program.enqueue(&self.pipeline.geometry(), target, event, payload, ended);
    }

    fn leaf(&mut self, thing: ThingId, leaf: Leaf) -> Value {
        self.program.leaf(&self.pipeline.geometry(), thing, leaf)
    }

    fn readout(&mut self, thing: ThingId, path: &str, value: Value) {
        self.program.set_readout(&self.pipeline.geometry(), thing, path, value);
    }

    fn bind(&mut self, thing: ThingId, leaf: Leaf, value: Value) {
        self.out.builtins = true;
        self.program.write_bind(&self.pipeline.geometry(), thing, leaf, value);
    }

    fn begin(&mut self, kind: TaskKind) {
        self.out.kind = Some(kind);
        self.out.builtins = false;
        self.out.propagation = Outcome::default();
        if let Some(boundary) = self.boundary.as_mut() {
            boundary.begin_task(kind, self.t);
        }
        self.program.begin_task(&self.pipeline.geometry(), kind, self.t);
    }

    fn end(&mut self) {
        let effects = self.program.end_task(&self.pipeline.geometry());
        if let Some(boundary) = self.boundary.as_mut() {
            self.out.deferred_data.extend(boundary.effects(effects.requests));
        } else {
            self.out.requests.extend(effects.requests);
        }
        self.out.focus.extend(effects.focus);
        let diagnostics = self.program.take_diagnostics();
        self.out.diagnostics.extend(diagnostics);
        if let Some(boundary) = self.boundary.as_mut() {
            boundary.end_task(self.out.propagation, self.out.builtins);
        }
    }

    fn modality(&mut self, modality: Modality) {
        if let Some(boundary) = self.boundary.as_mut() {
            boundary.modality(modality, self.t);
        }
        let effects = self.program.set_modality(&self.pipeline.geometry(), modality, self.t);
        if let Some(boundary) = self.boundary.as_mut() {
            self.out.deferred_data.extend(boundary.effects(effects.requests));
        } else {
            self.out.requests.extend(effects.requests);
        }
        self.out.focus.extend(effects.focus);
    }

    fn os(&self) -> Os {
        self.env.os
    }
}

impl<'a, 'scope> Cx<'a, 'scope> {
    /// The scroll tree the built-ins after a dispatch route on: each
    /// scroller from one of `from` outward with the sources it has now.
    fn sourced(&mut self, from: &[ThingId]) -> Sourced<'a> {
        let tree = Tree::new(self.pipeline);
        let mut sources = BTreeMap::new();
        for &start in from {
            for id in tree.chain(start) {
                if tree.scroller(id).is_some() && !sources.contains_key(&id) {
                    sources.insert(id, self.scroll_sources(id));
                }
            }
        }
        Sourced { tree, sources }
    }

    /// Where a scroller's offset and zoom take their values from now.
    fn scroll_sources(&mut self, scroller: ThingId) -> facts::ScrollSources {
        facts::ScrollSources {
            offset: self.bind_source(scroller, leaf!("scroll.offset")),
            zoom: self.bind_source(scroller, leaf!("scroll.zoom.value")),
        }
    }

    /// Where a bind leaf takes its value from now (schema/00 §9.2).
    fn bind_source(&mut self, thing: ThingId, leaf: Leaf) -> BindSource {
        self.program.bind_source(&self.pipeline.geometry(), thing, leaf)
    }
}

fn sym(name: &str) -> Value {
    Value::Symbol(Rc::from(name))
}

fn text(value: &str) -> Value {
    Value::Text(Rc::from(value))
}

/// Effective orientation uses the role and flow defaults of schema/05.
fn assist_horizontal(cx: &mut Cx<'_, '_>, thing: ThingId) -> bool {
    match cx.leaf(thing, leaf!("accessibility.semantics.orientation")) {
        Value::Symbol(orientation) if &*orientation == "horizontal" => return true,
        Value::Symbol(orientation) if &*orientation == "vertical" => return false,
        _ => {}
    }
    match cx.leaf(thing, leaf!("accessibility.role")) {
        Value::Symbol(role) if matches!(&*role, "slider" | "separator") => true,
        Value::Symbol(role) if &*role == "scrollbar" => false,
        _ => matches!(
            cx.leaf(thing, leaf!("layout.flow")),
            Value::Symbol(flow) if matches!(&*flow, "horizontal" | "wrap")
        ),
    }
}

fn fold_text(text: &str) -> String {
    crate::unicode::nfc(text)
        .chars()
        .map(crate::unicode::simple_case_fold)
        .collect::<String>()
        .trim_start()
        .to_string()
}

fn task_modality(modality: Modality) -> TaskModality {
    match modality {
        Modality::Keyboard => TaskModality::Keyboard,
        Modality::Touch => TaskModality::Touch,
        Modality::Pointer => TaskModality::Pointer,
    }
}

/// A4's same native name resolver also owns focus-scope typeahead.
fn focus_name(cx: &mut Cx<'_, '_>, thing: ThingId) -> String {
    accessible_name::name(cx, thing)
}

fn button_name(button: PointerButton) -> &'static str {
    match button {
        PointerButton::Primary => "primary",
        PointerButton::Secondary => "secondary",
        PointerButton::Middle => "middle",
        PointerButton::Back => "back",
        PointerButton::Forward => "forward",
    }
}

fn type_name(pointer_type: PointerType) -> &'static str {
    match pointer_type {
        PointerType::Mouse => "mouse",
        PointerType::Pen => "pen",
        PointerType::Touch => "touch",
    }
}

/// `desen::Modifiers`, with `mod` for the platform (06 §6.2 item 7).
fn modifiers_value(m: Modifiers, os: Os) -> Value {
    let mod_key = if is_apple(os) { m.cmd } else { m.ctrl };
    record(&[
        ("shift", Value::Boolean(m.shift)),
        ("alt", Value::Boolean(m.alt)),
        ("ctrl", Value::Boolean(m.ctrl)),
        ("cmd", Value::Boolean(m.cmd)),
        ("mod", Value::Boolean(mod_key)),
    ])
}

fn point_call(p: Point) -> PayloadCall {
    PayloadCall::Point { x: f64::from(p.x), y: f64::from(p.y) }
}

fn delta_call(position: Point, delta: Point) -> PayloadCall {
    let to = (f64::from(position.x), f64::from(position.y));
    PayloadCall::Delta { from: (to.0 - f64::from(delta.x), to.1 - f64::from(delta.y)), to }
}

fn axis(value: &Value) -> Option<ScrollAxis> {
    match value {
        Value::Symbol(s) => match &**s {
            "horizontal" => Some(ScrollAxis::Horizontal),
            "vertical" => Some(ScrollAxis::Vertical),
            "both" => Some(ScrollAxis::Both),
            _ => None,
        },
        _ => None,
    }
}

fn geometry_error(cx: &mut Cx<'_, '_>, error: GeometryError) {
    let (code, message) = match error {
        GeometryError::NotLaidOut(_) => {
            ("R7011", "A manipulation coordinate goes through a thing that was not laid out.")
        }
        GeometryError::Singular => {
            ("R7004", "The transform chain cannot map this manipulation coordinate: it is singular.")
        }
    };
    cx.out.diagnostics.push(Diagnostic::new(code, message));
}

/// Converts a vector with the current transform's linear part (06 §4.2).
fn vector(
    cx: &mut Cx<'_, '_>,
    thing: ThingId,
    point: layout::Point,
    from: Space,
    to: Space,
) -> Option<layout::Point> {
    match cx.pipeline.geometry().painted_vector(thing, point, from, to) {
        Ok(point) => Some(point),
        Err(error) => {
            geometry_error(cx, error);
            None
        }
    }
}

fn move_call(cx: &mut Cx<'_, '_>, thing: ThingId, point: layout::Point) -> Option<PayloadCall> {
    let p = vector(cx, thing, point, Space::World, Space::Viewport)?;
    Some(PayloadCall::Delta { from: (0.0, 0.0), to: (p.x, p.y) })
}

fn camera_scrolls(
    cx: &Cx<'_, '_>,
    thing: ThingId,
    include_self: bool,
) -> Vec<(ThingId, (layout::Point, f64))> {
    let mut scrolls = Vec::new();
    let mut camera = true;
    for t in cx.tree().chain(thing) {
        if camera
            && (include_self || t != thing)
            && let Some(s) = cx.tree().scroller(t)
        {
            scrolls.push((t, (s.offset, s.effective_zoom())));
        }
        let Some(entry) = cx.pipeline.entry_of(t) else { break };
        if entry.position == layout::PositionMode::Fixed {
            break;
        }
        camera = entry.position.in_flow();
    }
    scrolls.reverse();
    scrolls
}

/// Adds pointer motion and real camera changes in the gesture's own basis.
/// Geometry written by the design cannot feed back into the accumulated offset.
fn advance_pointer(
    cx: &mut Cx<'_, '_>,
    thing: ThingId,
    motion: &mut PointerMotion,
    position: Point,
    delta: Point,
    basis: Space,
) -> bool {
    let Some(d) =
        vector(cx, thing, layout::Point::new(f64::from(delta.x), f64::from(delta.y)), Space::Viewport, basis)
    else {
        return false;
    };
    let mut raw = layout::Point::new(motion.raw.x + d.x, motion.raw.y + d.y);
    let mut scrolls = motion.scrolls.clone();
    let mut previous_point =
        layout::Point::new(f64::from(motion.last_pointer.x), f64::from(motion.last_pointer.y));
    // Correct cameras outside in; inner corrections see restored outer cameras.
    for (scroller, previous) in &mut scrolls {
        if let Some(now) = cx.tree().scroller(*scroller) {
            let Some(local) = cx.tree().local_point(*scroller, previous_point) else {
                geometry_error(cx, GeometryError::Singular);
                return false;
            };
            let zoom_change = 1.0 / now.effective_zoom() - 1.0 / previous.1;
            let d = layout::Point::new(
                now.offset.x - previous.0.x + local.x * zoom_change,
                now.offset.y - previous.0.y + local.y * zoom_change,
            );
            let Some(viewport) = vector(cx, *scroller, d, Space::World, Space::Viewport) else {
                return false;
            };
            let Some(local) = vector(cx, thing, viewport, Space::Viewport, basis) else { return false };
            raw.x += local.x;
            raw.y += local.y;
            previous_point.x -= viewport.x;
            previous_point.y -= viewport.y;
            *previous = (now.offset, now.effective_zoom());
        }
    }
    motion.raw = raw;
    motion.scrolls = scrolls;
    motion.last_pointer = position;
    true
}

fn rotation_position(rotating: &Rotating, point: Point) -> f64 {
    let px = f64::from(point.x) - rotating.pivot.x;
    let py = f64::from(point.y) - rotating.pivot.y;
    let det = rotating.x.x * rotating.y.y - rotating.x.y * rotating.y.x;
    let x = (px * rotating.y.y - py * rotating.y.x) / det;
    let y = (py * rotating.x.x - px * rotating.x.y) / det;
    y.atan2(x).to_degrees()
}

fn resize_call(cx: &mut Cx<'_, '_>, thing: ThingId, point: layout::Point) -> Option<PayloadCall> {
    let p = vector(cx, thing, point, Space::Local, Space::Viewport)?;
    Some(PayloadCall::Delta { from: (0.0, 0.0), to: (p.x, p.y) })
}

fn clamped_move(moving: &Moving) -> layout::Point {
    let clamp = |horizontal: bool| {
        let (allowed, amount, begin, length) = if horizontal {
            (moving.axis.horizontal(), moving.motion.raw.x, moving.start.x, moving.start.width)
        } else {
            (moving.axis.vertical(), moving.motion.raw.y, moving.start.y, moving.start.height)
        };
        if !allowed {
            return 0.0;
        }
        let Some(bounds) = moving.bounds else { return amount };
        let (edge, size) = if horizontal { (bounds.x, bounds.width) } else { (bounds.y, bounds.height) };
        if length > size { 0.0 } else { amount.clamp(edge - begin, edge + size - begin - length) }
    };
    layout::Point::new(clamp(true), clamp(false))
}

/// A pointer event's name, filters and payload (schema/03 rows).
fn pointer_event(e: &PointerEvent<ThingId>, os: Os) -> (Event, Payload) {
    let button = e.button.unwrap_or(PointerButton::Primary);
    let base = Payload::default()
        .call("position", point_call(e.position))
        .field("type", sym(type_name(e.pointer_type)))
        .field("pressure", number(f64::from(e.pressure)))
        .field("modifiers", modifiers_value(e.modifiers, os))
        .thing("target", Some(e.target))
        .thing("over", e.over);
    match e.kind {
        PointerEventKind::Press => (
            Event::new("interaction.pointer.press").with("button", sym(button_name(button))),
            base.field("button", sym(button_name(button))).field("count", number(f64::from(e.count))),
        ),
        PointerEventKind::Release => (
            Event::new("interaction.pointer.release").with("button", sym(button_name(button))),
            base.call("delta", delta_call(e.position, e.delta))
                .field("button", sym(button_name(button)))
                .field("cancelled", Value::Boolean(e.cancelled))
                .field("moved", Value::Boolean(e.moved)),
        ),
        PointerEventKind::Move => {
            (Event::new("interaction.pointer.move"), base.call("delta", delta_call(e.position, e.delta)))
        }
        PointerEventKind::Click => (
            Event::new("interaction.pointer.click"),
            base.call("delta", delta_call(e.position, e.delta))
                .field("button", sym("primary"))
                .field("count", number(f64::from(e.count))),
        ),
        PointerEventKind::Tap => (
            Event::new("interaction.gesture.tap"),
            Payload::default()
                .call("position", point_call(e.position))
                .field("type", sym(type_name(e.pointer_type)))
                .field("count", number(f64::from(e.count)))
                .field("modifiers", modifiers_value(e.modifiers, os))
                .thing("target", Some(e.target)),
        ),
        PointerEventKind::LongPress => (Event::new("interaction.gesture.long-press"), base),
    }
}

impl InputState {
    // --- tasks ------------------------------------------------------------

    /// Publish the input's coordinates before its handlers or maintenance read them.
    pub fn prepare_input(&mut self, input: &InputKind) {
        if matches!(input, InputKind::Pointer(pointer) if matches!(pointer.kind, PointerPhase::Down | PointerPhase::Cancel))
        {
            self.selection.pending = None;
            self.selected_text_press = None;
        }
        match input {
            InputKind::Key(key) => self.window.set_modifiers(key.modifiers),
            InputKind::Pointer(pointer) => self.window.set_modifiers(pointer.modifiers),
            InputKind::Wheel(wheel) => self.window.set_modifiers(wheel.modifiers),
            InputKind::Drop(drop) => self.window.set_modifiers(drop.modifiers),
            _ => {}
        }
        self.focus_modality = match input {
            InputKind::Key(input) if sets_keyboard_modality(input) => TaskModality::Keyboard,
            InputKind::Text(_) => TaskModality::Keyboard,
            InputKind::Pointer(pointer) if pointer.pointer_type == PointerType::Touch => TaskModality::Touch,
            InputKind::Pointer(_)
            | InputKind::Wheel(_)
            | InputKind::Gesture(_)
            | InputKind::Swipe(_)
            | InputKind::Drop(_)
            | InputKind::Clipboard(_) => TaskModality::Pointer,
            _ => self.focus_modality,
        };
        match input {
            InputKind::Pointer(input) if input.pointer_type != PointerType::Touch => {
                let previous = self.position;
                self.pointer_input = Some(input.clone());
                self.position = match input.kind {
                    PointerPhase::Leave => None,
                    _ => Some(input.position),
                };
                self.last_position = self.position.or(self.last_position);
                self.delta = match (previous, self.position) {
                    (Some(a), Some(b)) => Point { x: b.x - a.x, y: b.y - a.y },
                    _ => Point { x: 0.0, y: 0.0 },
                };
            }
            InputKind::Wheel(input) => {
                self.position = Some(input.position);
                self.last_position = self.position;
            }
            InputKind::Gesture(input) => {
                self.position = Some(input.position);
                self.last_position = self.position;
            }
            InputKind::Drop(input) => {
                self.position = Some(input.position);
                self.last_position = self.position;
            }
            InputKind::Swipe(input) => {
                self.position = Some(input.position);
                self.last_position = self.position;
            }
            _ => {}
        }
    }

    fn native_claims<'a>(&mut self, cx: &mut Cx<'a, '_>, origin: Option<ThingId>) -> Claims<'a> {
        let chain: Vec<_> =
            origin.map(|thing| Tree::new(cx.pipeline).chain(thing).collect()).unwrap_or_default();
        let mut editable = true;
        let mut movable = BTreeMap::new();
        let mut resizable = BTreeMap::new();
        let mut draggable = BTreeMap::new();
        let mut reorder = BTreeMap::new();
        for &thing in chain.iter().rev() {
            editable &= cx.leaf(thing, leaf!("manipulation.editable")) != Value::Boolean(false);
            movable.insert(
                thing,
                editable && axis(&cx.leaf(thing, leaf!("manipulation.movable.axis"))).is_some(),
            );
            let resize_axis = axis(&cx.leaf(thing, leaf!("manipulation.resizable.axis")));
            resizable.insert(thing, editable && resize_axis.is_some());
            draggable.insert(thing, self.drag_offer(cx, thing) || self.selected_text_source() == Some(thing));
            reorder.insert(thing, self.reorder_owner(cx, thing).is_some());
        }
        Claims { tree: Tree::new(cx.pipeline), movable, resizable, draggable, reorder }
    }

    fn native_drag_source(&mut self, cx: &mut Cx<'_, '_>, input: &PointerInput) -> Option<ThingId> {
        if input.kind != PointerPhase::Down
            || input.button.unwrap_or(PointerButton::Primary) != PointerButton::Primary
            || self.pointer.sequence_pointer() != Some(input.pointer)
        {
            return None;
        }
        let claims = self.native_claims(cx, self.pointer.capture_target());
        self.pointer.native_drag_source(&claims, self.window.is_held("Space"))
    }

    /// A mouse, pen or touch input (06 §5). A touch contact hit-tests where
    /// it is but never becomes the hover position (06 §5.8 item 1).
    pub fn pointer_input(&mut self, cx: &mut Cx<'_, '_>, input: &PointerInput, id: u64) {
        let touch = input.pointer_type == PointerType::Touch;
        if touch && input.kind == PointerPhase::Cancel && self.pending_native_custody(input.pointer) {
            // The actual selected native session now owns this contact. Its
            // real move/terminal advances the same pending sequence; this is
            // not a second press or a manufactured drag start.
            cx.out.consumed = true;
            return;
        }
        let snapshot_press = input.kind == PointerPhase::Down
            && input.button.unwrap_or(PointerButton::Primary) == PointerButton::Primary
            && self.pointer.sequence_pointer().is_none();
        if snapshot_press {
            self.discard_pressed_drag(cx);
        }
        if input.kind == PointerPhase::Down && self.pointer.sequence_pointer().is_none() {
            self.text_handle_drag = None;
            self.release_window_text_handle();
        }
        if let Some(drag) = self.text_handle_drag.as_mut().filter(|h| h.pointer.pointer == input.pointer) {
            drag.pointer = input.clone();
        }
        let owns_press = self.pointer.sequence_pointer() == Some(input.pointer);
        let at = if touch { Some(input.position) } else { self.position };
        let gestures = if touch { self.touch_gestures(input, cx.env.density) } else { Vec::new() };
        let (mut hit, zone) = at.map_or((None, None), |p| {
            resizing::hit(cx.pipeline, layout::Point::new(f64::from(p.x), f64::from(p.y)), cx.env.density)
        });
        self.observe_scroll_contact(cx, input, hit);
        let handle = (touch && input.kind == PointerPhase::Down && self.pointer.capture_target().is_none())
            .then(|| {
                super::text_handles::hit(
                    cx.pipeline,
                    layout::Point::new(f64::from(input.position.x), f64::from(input.position.y)),
                )
            })
            .flatten()
            .filter(|h| {
                (self.touch_handles == Some(h.thing) && self.focus.focused_thing() == Some(h.thing))
                    || self.window_text_handle_owner(h.thing)
            });
        let caret = (touch
            && input.kind == PointerPhase::Down
            && handle.is_none()
            && self.pointer.capture_target().is_none())
        .then(|| {
            super::text_handles::caret_hit(
                cx.pipeline,
                layout::Point::new(f64::from(input.position.x), f64::from(input.position.y)),
            )
        })
        .flatten()
        .filter(|h| self.touch_handles == Some(h.thing) && self.focus.focused_thing() == Some(h.thing));
        if let Some(handle) = handle.or(caret) {
            hit = Some(handle.thing);
            if self.window_text_handle_press(handle, input) {
                // The actual native handle owner already captured its opposite position.
            } else if let Some(model) = self.texts.get(&handle.thing) {
                let (start, end) = model.selection_range();
                self.text_handle_drag = Some(TextHandleDrag {
                    thing: handle.thing,
                    anchor: (start != end).then_some(if handle.end { start } else { end }),
                    offset: Point {
                        x: input.position.x - handle.caret.x as f32,
                        y: input.position.y - handle.caret.y as f32,
                    },
                    pointer: input.clone(),
                });
            }
        }
        if input.kind == PointerPhase::Down && self.pointer.capture_target().is_none() {
            self.press_zone = hit.zip(zone);
            self.press_position = Some(input.position);
            self.drag_press = Some((input.pointer, id));
        }
        let bar = at.and_then(|p| scrollbar_at(cx, hit, p));
        if !touch {
            cx.out.strip = Some(bar.map(|b| b.scroller));
        }
        // Only a touch contact's end is an activation (06 §4.9 item 1).
        let activation = if touch {
            input.kind == PointerPhase::Up
        } else {
            matches!(input.kind, PointerPhase::Down | PointerPhase::Up)
        };
        cx.modality(if touch { Modality::Touch } else { Modality::Pointer });
        cx.begin(TaskKind::Input { activation });
        match input.kind {
            PointerPhase::Down
                if self.pointer.sequence_pointer().is_none() && (hit.is_some() || bar.is_some()) =>
            {
                cx.program.history_input(HistoryInput::PointerPress(input.pointer));
            }
            PointerPhase::Up
                if self.pointer.sequence_pointer() == Some(input.pointer)
                    && self.pointer.sequence_button()
                        == Some(input.button.unwrap_or(PointerButton::Primary)) =>
            {
                cx.program.history_input(HistoryInput::PointerEnd(input.pointer));
            }
            PointerPhase::Cancel if self.pointer.sequence_pointer() == Some(input.pointer) => {
                cx.program.history_input(HistoryInput::PointerEnd(input.pointer));
            }
            _ => {}
        }
        self.focus.modality_changed(false);
        let primary_down = input.kind == PointerPhase::Down
            && input.button.unwrap_or(PointerButton::Primary) == PointerButton::Primary;
        // A scrollbar press never moves focus; a track press pages once, a
        // thumb press starts a drag (S12).
        let press_bar = bar.filter(|_| primary_down && self.pointer.capture_target().is_none());
        if let Some(b) = press_bar {
            let scroller = cx.tree().scroller(b.scroller);
            let thickness = scroll_thickness(cx, b.scroller);
            if let Some(s) = scroller {
                if b.on_thumb {
                    self.bar_drag =
                        Some(BarDrag { scroller: b.scroller, vertical: b.vertical, start: s.offset });
                } else {
                    let offset = track_press_offset(&s, b.vertical, b.along, thickness);
                    self.scroll_to(cx, b.scroller, offset, None);
                }
            }
        }
        // A primary press that takes focus from an editing input commits
        // first, with the emits of the commit drained (06 §9.3 item 4); a
        // touch commits at its tap.
        self.committed = None;
        if primary_down
            && !touch
            && press_bar.is_none()
            && let Some(target) = hit
            && self.pointer.capture_target().is_none()
            && let Some(editing) = self.editing_thing(cx)
        {
            let tree = cx.tree();
            let lands = if tree.active(target) { press_focus(&tree, target) } else { None };
            if lands != Some(editing) {
                self.commit_leave(cx, editing);
                self.committed = Some(editing);
            }
        }
        let mut steps = Vec::new();
        let origin = self.pointer.capture_target().or(hit);
        let chain: Vec<_> = origin.map(|t| cx.tree().chain(t).collect()).unwrap_or_default();
        let tree = self.native_claims(cx, origin);
        for &thing in chain.iter().rev() {
            if self.press_zone.is_none()
                && tree.claims(thing).resizable
                && self.pointer.capture_target() == Some(thing)
                && let Some(position) = self.press_position
                && let Some(axis) = axis(&cx.leaf(thing, leaf!("manipulation.resizable.axis")))
                && let Value::Number(size) = cx.leaf(thing, leaf!("manipulation.resizable.hit-size"))
                && let Some(zone) = resizing::zone_for(
                    cx.pipeline,
                    thing,
                    layout::Point::new(f64::from(position.x), f64::from(position.y)),
                    cx.env.density,
                    axis,
                    size,
                )
            {
                self.press_zone = Some((thing, HandleZone::Resize(zone)));
                self.pointer.refresh_zone(thing, Zone::Resize);
            }
        }
        {
            let space = self.window.is_held("Space");
            let press = match press_bar {
                Some(b) => PressHit { target: Some(b.scroller), zone: None, scrollbar: true },
                None => PressHit {
                    target: hit,
                    zone: if handle.is_some() {
                        Some(Zone::TextSelection)
                    } else if caret.is_some() {
                        Some(Zone::TextCaret)
                    } else {
                        zone.map(|z| match z {
                            HandleZone::Resize(_) => Zone::Resize,
                            HandleZone::Rotate => Zone::Rotate,
                        })
                    },
                    scrollbar: false,
                },
            };
            self.pointer.input(input, cx.t, press, &tree, space, &mut steps);
        }
        self.run_steps(cx, &mut steps, input.modifiers.shift);
        let pressed = steps.iter().any(|step| {
            matches!(step,
            PointerStep::Dispatch(event) if event.kind == PointerEventKind::Press
                && event.button == Some(PointerButton::Primary))
        });
        let tapped = steps.iter().any(|step| matches!(step, PointerStep::FollowUp(FollowUp::Tap { .. })));
        if touch {
            let cancelled = self.touches.len() > 1
                || input.kind == PointerPhase::Cancel && owns_press
                || steps.iter().any(|step| {
                    matches!(
                        step,
                        PointerStep::ClaimStart(_)
                            | PointerStep::Dispatch(PointerEvent { cancelled: true, .. })
                    )
                });
            if cancelled {
                self.text_press = None;
            }
            if input.kind == PointerPhase::Up {
                if tapped {
                    if let Some(press) = self.text_press.take().filter(|press| press.pointer == input.pointer)
                    {
                        self.text_releases.insert(press.input, (id, self.window_revision));
                        if let Some((target, revision)) = press.focus {
                            self.text_activations.insert(id, (target, revision));
                        }
                    }
                    cx.out.focus_activation =
                        Some(FocusActivation::Input { id, window: self.window_revision });
                } else if owns_press {
                    self.text_press = None;
                }
            } else if input.kind == PointerPhase::Down && pressed && !cancelled {
                self.text_press = Some(TextPress { pointer: input.pointer, input: id, focus: None });
                cx.out.focus_activation = Some(FocusActivation::TouchPress(id));
            }
        } else if pressed
            || steps.iter().any(|step| matches!(step, PointerStep::FollowUp(FollowUp::Click { .. })))
        {
            cx.out.focus_activation = Some(FocusActivation::Input { id, window: self.window_revision });
        }
        if !touch {
            self.update_hover(cx, hit);
        }
        self.update_capture(cx, hit);
        self.end_task(cx);
        self.follow_ups(cx);
        if matches!(input.kind, PointerPhase::Up | PointerPhase::Cancel) {
            self.selected_text_press = None;
        }
        if matches!(input.kind, PointerPhase::Up | PointerPhase::Cancel)
            && self.text_handle_drag.as_ref().is_some_and(|h| h.pointer.pointer == input.pointer)
        {
            self.text_handle_drag = None;
        }
        self.release_scroll_contact(cx, input);
        for gesture in gestures {
            match gesture.kind {
                GestureKind::Pinch => self.pinch(cx, &gesture, true),
                GestureKind::Rotate => {
                    self.rotate_gesture(cx, &gesture, true, gesture.phase == GesturePhase::Cancel)
                }
            }
        }
        if snapshot_press {
            self.freeze_pressed_drag(cx, input, id);
        } else if matches!(input.kind, PointerPhase::Up | PointerPhase::Cancel)
            && self.pressed_drag.as_ref().is_some_and(|press| press.pointer == input.pointer)
        {
            self.discard_pressed_drag(cx);
        }
    }

    fn run_steps(&mut self, cx: &mut Cx<'_, '_>, steps: &mut Vec<PointerStep<ThingId>>, shift: bool) {
        // The pointer machine has already claimed or ended its gesture;
        // move handlers observe the current scroll ownership.
        self.sync_scroll_activity(cx);
        let mut index = 0;
        while let Some(step) = steps.get(index).copied() {
            index += 1;
            match step {
                PointerStep::Dispatch(event) => {
                    if event.kind == PointerEventKind::Release && event.cancelled {
                        self.discard_pressed_drag(cx);
                        self.text_handle_drag = None;
                        self.selection.pending = None;
                        self.selected_text_press = None;
                    }
                    let (name, payload) = pointer_event(&event, cx.os());
                    let outcome = cx.dispatch(event.target, &name, &payload);
                    if event.kind == PointerEventKind::Press {
                        if outcome.prevented {
                            self.scroll_motion.contact = None;
                        }
                        self.pointer.press_dispatched(outcome.prevented, steps);
                    }
                }
                PointerStep::PressBuiltins { target } => {
                    let count = steps
                        .iter()
                        .find_map(|s| match s {
                            PointerStep::Dispatch(e) if e.kind == PointerEventKind::Press => Some(e.count),
                            _ => None,
                        })
                        .unwrap_or(1);
                    self.press_builtins(cx, target, count, shift, self.position, TaskModality::Pointer);
                    let modifiers = steps
                        .iter()
                        .find_map(|step| match step {
                            PointerStep::Dispatch(event) if event.kind == PointerEventKind::Press => {
                                Some(event.modifiers)
                            }
                            _ => None,
                        })
                        .unwrap_or_default();
                    self.selection.pending = self.selection_press(cx, target, modifiers);
                }
                PointerStep::FollowUp(next) => self.queue.push_back(Next::Pointer(next)),
                PointerStep::ClaimStart(claim) => {
                    self.selection.pending = None;
                    if claim.kind != ClaimKind::TextSelection {
                        self.text_handle_drag = None;
                    }
                    cx.out.builtins = true;
                    cx.out.consumed = true;
                    self.start_scroll_claim(claim.kind, claim.thing);
                    if claim.kind == ClaimKind::Move {
                        self.start_move(cx, claim.thing, None);
                    } else if claim.kind == ClaimKind::Resize {
                        self.start_resize(cx, claim.thing);
                    } else if claim.kind == ClaimKind::Rotate {
                        self.start_rotate(cx, claim.thing);
                    } else if matches!(claim.kind, ClaimKind::Drag | ClaimKind::Reorder) {
                        self.start_internal_drag(cx, claim.thing, claim.kind == ClaimKind::Reorder);
                    }
                    self.selected_text_press = None;
                }
                PointerStep::ClaimMove { claim, position, delta, total } => match claim.kind {
                    ClaimKind::Resize => self.resize_pointer(cx, claim.thing, position, delta),
                    ClaimKind::Rotate => self.rotate_pointer(cx, position),
                    ClaimKind::Move => self.move_pointer(cx, claim.thing, position, delta),
                    ClaimKind::TextSelection => self.drag_select(cx, claim.thing, position),
                    ClaimKind::ScrollPan => self.pan(cx, claim.thing, delta),
                    ClaimKind::Scrollbar => self.drag_thumb(cx, total),
                    ClaimKind::Drag | ClaimKind::Reorder => self.move_internal_drag(cx, position),
                },
                PointerStep::ClaimEnd { claim, cancelled } => {
                    cx.out.builtins = true;
                    cx.out.consumed = true;
                    if claim.kind == ClaimKind::Move {
                        self.end_move(cx, cancelled);
                    } else if claim.kind == ClaimKind::Resize {
                        self.end_resize(cx, cancelled);
                    } else if claim.kind == ClaimKind::Rotate {
                        self.end_rotate(cx, cancelled);
                    } else if matches!(claim.kind, ClaimKind::Drag | ClaimKind::Reorder) {
                        self.end_internal_drag(cx, cancelled);
                    }
                    if claim.kind == ClaimKind::ScrollPan {
                        self.end_scroll_pan(cx, claim.thing, cancelled);
                    }
                    if claim.kind == ClaimKind::TextSelection {
                        if let Some(model) = self.texts.get_mut(&claim.thing) {
                            model.pointer_release();
                        }
                        self.text_handle_drag = None;
                        self.release_window_text_handle();
                    }
                    if claim.kind == ClaimKind::Scrollbar {
                        self.bar_drag = None;
                    }
                }
            }
        }
    }

    fn editable(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId) -> bool {
        let chain: Vec<_> = cx.tree().chain(thing).collect();
        chain.into_iter().all(|t| cx.leaf(t, leaf!("manipulation.editable")) != Value::Boolean(false))
    }

    fn start_move(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId, key: Option<String>) {
        let Some(axis) = axis(&cx.leaf(thing, leaf!("manipulation.movable.axis"))) else { return };
        self.end_move(cx, true);
        let geometry = cx.pipeline.geometry();
        let start = match geometry.bounds(thing, Space::World) {
            Ok(bounds) => bounds,
            Err(error) => {
                geometry_error(cx, error);
                return;
            }
        };
        let viewport = match geometry.bounds(thing, Space::Viewport) {
            Ok(bounds) => bounds,
            Err(error) => {
                geometry_error(cx, error);
                return;
            }
        };
        let center =
            layout::Point::new(viewport.x + viewport.width / 2.0, viewport.y + viewport.height / 2.0);
        let bounds = match cx.leaf(thing, leaf!("manipulation.movable.bounds")) {
            Value::Thing(reference) => {
                let Some(bound) = cx.program.thing_id(reference) else {
                    geometry_error(cx, GeometryError::NotLaidOut(thing));
                    return;
                };
                let geometry = cx.pipeline.geometry();
                let result = geometry
                    .bounds(bound, Space::Viewport)
                    .and_then(|rect| geometry.convert_rect(thing, rect, Space::Viewport, Space::World));
                match result {
                    Ok(bounds) => Some(bounds),
                    Err(error) => {
                        geometry_error(cx, error);
                        return;
                    }
                }
            }
            _ => None,
        };
        let scrolls = camera_scrolls(cx, thing, true);
        self.moving = Some(Moving {
            thing,
            axis,
            start,
            bounds,
            motion: PointerMotion {
                raw: layout::Point::ZERO,
                scrolls,
                last_pointer: self.press_position.or(self.pointer.position()).unwrap_or_default(),
            },
            offset: layout::Point::ZERO,
            center,
            key,
        });
        cx.out.anchoring_skips.push(thing);
        cx.readout(thing, "manipulation.dragging", Value::Boolean(true));
        let position = if self.moving.as_ref().is_some_and(|m| m.key.is_some()) {
            PayloadCall::Point { x: center.x, y: center.y }
        } else {
            point_call(self.pointer.position().unwrap_or_default())
        };
        let payload = Payload::default()
            .call("position", position)
            .field("modifiers", modifiers_value(self.current_modifiers(), cx.os()));
        cx.dispatch(thing, &Event::new("manipulation.movable.start"), &payload);
    }

    fn current_modifiers(&self) -> Modifiers {
        if self.moving.as_ref().is_some_and(|m| m.key.is_some()) {
            self.window.modifiers()
        } else {
            self.pointer_input.as_ref().map_or(self.window.modifiers(), |p| p.modifiers)
        }
    }

    fn move_pointer(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId, position: Point, delta: Point) {
        let Some(mut moving) = self.moving.take().filter(|m| m.thing == thing) else { return };
        if advance_pointer(cx, thing, &mut moving.motion, position, delta, Space::World) {
            self.report_move(cx, &mut moving, point_call(position));
        }
        self.moving = Some(moving);
    }

    fn report_move(&mut self, cx: &mut Cx<'_, '_>, moving: &mut Moving, position: PayloadCall) {
        let offset = clamped_move(moving);
        let delta = layout::Point::new(offset.x - moving.offset.x, offset.y - moving.offset.y);
        let (Some(delta_call), Some(offset_call)) =
            (move_call(cx, moving.thing, delta), move_call(cx, moving.thing, offset))
        else {
            return;
        };
        moving.offset = offset;
        cx.out.anchoring_skips.push(moving.thing);
        let payload = Payload::default()
            .call("position", position)
            .call("delta", delta_call)
            .call("offset", offset_call)
            .field(
                "modifiers",
                modifiers_value(
                    if moving.key.is_some() {
                        self.window.modifiers()
                    } else {
                        self.pointer_input.as_ref().map_or(self.window.modifiers(), |p| p.modifiers)
                    },
                    cx.os(),
                ),
            );
        cx.dispatch(moving.thing, &Event::new("manipulation.movable.move"), &payload);
    }

    fn end_move(&mut self, cx: &mut Cx<'_, '_>, cancelled: bool) {
        if !cancelled
            && let Some(moving) = &self.moving
            && moving.key.is_none()
            && let Some(position) = self.pointer.position()
            && (position != moving.motion.last_pointer
                || moving.motion.scrolls.iter().any(|&(thing, (offset, zoom))| {
                    cx.tree()
                        .scroller(thing)
                        .is_some_and(|s| s.offset != offset || s.effective_zoom() != zoom)
                }))
        {
            let delta = Point {
                x: position.x - moving.motion.last_pointer.x,
                y: position.y - moving.motion.last_pointer.y,
            };
            self.move_pointer(cx, moving.thing, position, delta);
        }
        let Some(moving) = self.moving.take() else { return };
        cx.readout(moving.thing, "manipulation.dragging", Value::Boolean(false));
        cx.out.anchoring_skips.push(moving.thing);
        if cx.pipeline.entry_of(moving.thing).is_none() {
            return;
        }
        let position = if moving.key.is_some() {
            let Some(d) = vector(cx, moving.thing, moving.offset, Space::World, Space::Viewport) else {
                return;
            };
            PayloadCall::Point { x: moving.center.x + d.x, y: moving.center.y + d.y }
        } else {
            point_call(self.pointer.position().or(self.last_position).unwrap_or_default())
        };
        let Some(offset) = move_call(cx, moving.thing, moving.offset) else { return };
        let payload = Payload::default()
            .call("position", position)
            .call("offset", offset)
            .field("cancelled", Value::Boolean(cancelled));
        cx.dispatch(moving.thing, &Event::new("manipulation.movable.end"), &payload);
    }

    fn start_resize(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId) {
        let Some((_, HandleZone::Resize(zone))) = self.press_zone.filter(|&(target, _)| target == thing)
        else {
            return;
        };
        if !self.editable(cx, thing) || axis(&cx.leaf(thing, leaf!("manipulation.resizable.axis"))).is_none()
        {
            return;
        }
        self.end_move(cx, true);
        self.end_resize(cx, true);
        let start = match cx.pipeline.geometry().bounds(thing, Space::Local) {
            Ok(bounds) => bounds,
            Err(error) => {
                geometry_error(cx, error);
                return;
            }
        };
        let proportional =
            cx.leaf(thing, leaf!("manipulation.resizable.lock-aspect-ratio")) == Value::Boolean(true);
        if proportional && (start.width <= 0.0 || start.height <= 0.0) {
            cx.out.diagnostics.push(Diagnostic::new(
                "R7005",
                "Proportional resizing needs a positive measured width and height.",
            ));
            return;
        }
        self.resizing = Some(Resizing {
            thing,
            zone,
            start,
            proportional,
            motion: PointerMotion {
                raw: layout::Point::ZERO,
                scrolls: camera_scrolls(cx, thing, false),
                last_pointer: self.press_position.or(self.pointer.position()).unwrap_or_default(),
            },
            offset: layout::Point::ZERO,
        });
        cx.out.anchoring_skips.push(thing);
        cx.readout(thing, "manipulation.dragging", Value::Boolean(true));
        let payload = Payload::default()
            .field("zone", sym(zone.name()))
            .call("position", point_call(self.pointer.position().unwrap_or_default()))
            .field("modifiers", modifiers_value(self.current_modifiers(), cx.os()));
        cx.dispatch(thing, &Event::new("manipulation.resizable.start"), &payload);
    }

    fn resize_pointer(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId, position: Point, delta: Point) {
        let Some(mut resizing) = self.resizing.take().filter(|r| r.thing == thing) else { return };
        if advance_pointer(cx, thing, &mut resizing.motion, position, delta, Space::Local) {
            let offset = resizing.zone.offset(resizing.motion.raw, resizing.start, resizing.proportional);
            let delta = layout::Point::new(offset.x - resizing.offset.x, offset.y - resizing.offset.y);
            if let (Some(delta), Some(offset_call)) =
                (resize_call(cx, thing, delta), resize_call(cx, thing, offset))
            {
                resizing.offset = offset;
                cx.out.anchoring_skips.push(thing);
                let payload = Payload::default()
                    .field("zone", sym(resizing.zone.name()))
                    .call("position", point_call(position))
                    .call("delta", delta)
                    .call("offset", offset_call)
                    .field("modifiers", modifiers_value(self.current_modifiers(), cx.os()));
                cx.dispatch(thing, &Event::new("manipulation.resizable.resize"), &payload);
            }
        }
        self.resizing = Some(resizing);
    }

    fn end_resize(&mut self, cx: &mut Cx<'_, '_>, cancelled: bool) {
        if !cancelled
            && let Some(resizing) = &self.resizing
            && let Some(position) = self.pointer.position()
            && (position != resizing.motion.last_pointer
                || resizing.motion.scrolls.iter().any(|&(thing, (offset, zoom))| {
                    cx.tree()
                        .scroller(thing)
                        .is_some_and(|s| s.offset != offset || s.effective_zoom() != zoom)
                }))
        {
            let delta = Point {
                x: position.x - resizing.motion.last_pointer.x,
                y: position.y - resizing.motion.last_pointer.y,
            };
            self.resize_pointer(cx, resizing.thing, position, delta);
        }
        let Some(resizing) = self.resizing.take() else { return };
        cx.readout(resizing.thing, "manipulation.dragging", Value::Boolean(false));
        cx.out.anchoring_skips.push(resizing.thing);
        if cx.pipeline.entry_of(resizing.thing).is_none() {
            return;
        }
        let Some(offset) = resize_call(cx, resizing.thing, resizing.offset) else { return };
        let payload = Payload::default()
            .field("zone", sym(resizing.zone.name()))
            .call("offset", offset)
            .field("cancelled", Value::Boolean(cancelled));
        cx.dispatch(resizing.thing, &Event::new("manipulation.resizable.end"), &payload);
    }

    fn start_rotate(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId) {
        let position = self.press_position.or(self.position).unwrap_or_default();
        self.start_rotate_at(cx, thing, position, true);
    }

    fn start_rotate_at(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId, position: Point, pointer: bool) {
        if !self.editable(cx, thing)
            || cx.leaf(thing, leaf!("manipulation.rotatable.enabled")) != Value::Boolean(true)
        {
            return;
        }
        let geometry = cx.pipeline.geometry();
        let Ok(bounds) = geometry.bounds(thing, Space::Local) else { return };
        let Some(entry) = cx.pipeline.entry_of(thing) else { return };
        let Some(style) = cx.pipeline.tree.style(entry.node) else { return };
        let transform = style.transform.unwrap_or_default();
        let origin = layout::Point::new(
            transform.origin[0].resolve_or_px(Some(bounds.width)),
            transform.origin[1].resolve_or_px(Some(bounds.height)),
        );
        let Ok(pivot) = geometry.painted_point(thing, origin, Space::Local, Space::Viewport) else { return };
        let Ok(x) =
            geometry.convert_vector(thing, layout::Point::new(1.0, 0.0), Space::Local, Space::Viewport)
        else {
            return;
        };
        let Ok(y) =
            geometry.convert_vector(thing, layout::Point::new(0.0, 1.0), Space::Local, Space::Viewport)
        else {
            return;
        };
        if (x.x * y.y - x.y * y.x).abs() <= f64::EPSILON {
            return;
        }
        self.end_rotate(cx, true);
        let mut rotating = Rotating { thing, pivot, x, y, last: 0.0, raw: 0.0, angle: 0.0, pointer };
        rotating.last = rotation_position(&rotating, position);
        self.rotating = Some(rotating);
        cx.readout(thing, "manipulation.dragging", Value::Boolean(true));
        let payload = Payload::default()
            .call("position", point_call(position))
            .field("modifiers", modifiers_value(self.current_modifiers(), cx.os()));
        cx.dispatch(thing, &Event::new("manipulation.rotatable.start"), &payload);
    }

    fn rotate_pointer(&mut self, cx: &mut Cx<'_, '_>, position: Point) {
        let Some(mut rotating) = self.rotating.take() else { return };
        let next = rotation_position(&rotating, position);
        rotating.raw += (next - rotating.last + 180.0).rem_euclid(360.0) - 180.0;
        rotating.last = next;
        self.report_rotation(cx, &mut rotating);
        self.rotating = Some(rotating);
    }

    fn report_rotation(&self, cx: &mut Cx<'_, '_>, rotating: &mut Rotating) {
        let step = match cx.leaf(rotating.thing, leaf!("manipulation.rotatable.step")) {
            Value::Angle(step) if step > 0.0 => Some(step),
            _ => None,
        };
        let step = if self.current_modifiers().shift {
            if step.is_some() { None } else { Some(ROTATE_SHIFT_SNAP_DEG) }
        } else {
            step
        };
        let angle = step.map_or(rotating.raw, |step| (rotating.raw / step).round() * step);
        let payload = Payload::default()
            .field("angle", Value::Angle(angle))
            .field("change", Value::Angle(angle - rotating.angle))
            .field("modifiers", modifiers_value(self.current_modifiers(), cx.os()));
        rotating.angle = angle;
        cx.dispatch(rotating.thing, &Event::new("manipulation.rotatable.rotate"), &payload);
    }

    fn end_rotate(&mut self, cx: &mut Cx<'_, '_>, cancelled: bool) {
        if !cancelled
            && self.rotating.as_ref().is_some_and(|r| r.pointer)
            && let Some(position) = self.pointer.position()
        {
            self.rotate_pointer(cx, position);
        }
        let Some(rotating) = self.rotating.take() else { return };
        cx.readout(rotating.thing, "manipulation.dragging", Value::Boolean(false));
        if cx.pipeline.entry_of(rotating.thing).is_none() {
            return;
        }
        let payload = Payload::default()
            .field("angle", Value::Angle(rotating.angle))
            .field("cancelled", Value::Boolean(cancelled));
        cx.dispatch(rotating.thing, &Event::new("manipulation.rotatable.end"), &payload);
    }

    pub(super) fn resize_cursor(&self, pipeline: &Pipeline) -> Option<Cursor> {
        self.resizing.as_ref().and_then(|r| r.zone.cursor(pipeline, r.thing))
    }

    pub(super) fn zone_cursor(&self, pipeline: &Pipeline, density: f64) -> Option<Cursor> {
        let position = self.position?;
        let (thing, zone) = resizing::hit(
            pipeline,
            layout::Point::new(f64::from(position.x), f64::from(position.y)),
            density,
        );
        zone?.cursor(pipeline, thing?)
    }

    /// The primary press built-ins (06 §7.4, schema/03 I3 Pointer): focus
    /// moves to the innermost focusable ancestor-or-self, and a text input
    /// puts its caret at the pointer.
    /// A touch runs them at its tap, at the tap's position (06 §5.8 item 2).
    pub(super) fn foreign_focus_member(&self, scope: ThingId) -> Option<&super::window_focus::Target> {
        self.foreign_focus_members.get(&scope)
    }

    pub(super) fn focus_modality(&self) -> TaskModality {
        self.focus_modality
    }

    pub(super) fn escape_active(&self) -> bool {
        self.pointer.active_claim().is_some()
            || self.moving.as_ref().is_some_and(|moving| moving.key.is_some())
            || self.rotation_target.is_some()
    }

    pub(super) fn scope_input(&mut self, cx: &mut Cx<'_, '_>, raw: &InputKind, id: u64) {
        match raw {
            InputKind::Pointer(pointer) => self.pointer_input(cx, pointer, id),
            InputKind::Swipe(swipe) => self.swipe_input(cx, swipe),
            InputKind::Drop(drop) => self.drop_input(cx, drop),
            InputKind::Key(key) => self.key_input(cx, key),
            InputKind::Text(text) => self.text_input(cx, text),
            InputKind::Clipboard(clipboard) => self.clipboard_input(cx, clipboard),
            InputKind::SelectAll { token } => self.select_all_input(cx, *token),
            _ => {}
        }
    }

    pub(super) fn scope_input_builtins(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        raw: &InputKind,
        events: &[(Event, Payload)],
    ) {
        match raw {
            InputKind::Pointer(pointer) => {
                for (event, payload) in events {
                    self.scope_pointer_builtins(cx, target, pointer, event, payload);
                }
            }
            InputKind::Key(key) if key.kind == KeyPhase::Down => {
                let focused = self.focused(cx);
                self.key_chain(cx, key, focused, target);
            }
            InputKind::Clipboard(clipboard) => {
                self.clipboard_default(cx, clipboard.command, clipboard.text.as_deref(), target)
            }
            _ => {}
        }
    }

    pub(super) fn owns_pointer(&self, pointer: u64) -> bool {
        self.pointer.sequence_pointer() == Some(pointer) || self.touches.iter().any(|(id, _)| *id == pointer)
    }

    /// Host defaults use the actual translated event and the same native
    /// implementations, after a child task selected no builtin.
    pub(super) fn scope_pointer_builtins(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        raw: &PointerInput,
        event: &Event,
        payload: &Payload,
    ) {
        let point = payload.calls.iter().find_map(|(name, call)| match (&**name, call) {
            ("position", PayloadCall::Point { x, y }) => Some(Point { x: *x as f32, y: *y as f32 }),
            _ => None,
        });
        match event.path {
            "interaction.pointer.press" if raw.pointer_type != PointerType::Touch => {
                if let Some(Field::Value(Value::Number(count))) = payload.get("count") {
                    self.press_builtins(
                        cx,
                        target,
                        *count as u32,
                        raw.modifiers.shift,
                        point,
                        TaskModality::Pointer,
                    );
                    self.selection.pending = self.selection_press(cx, target, raw.modifiers);
                }
            }
            "interaction.gesture.tap" => {
                if let Some(Field::Value(Value::Number(count))) = payload.get("count") {
                    self.press_builtins(
                        cx,
                        target,
                        *count as u32,
                        raw.modifiers.shift,
                        point,
                        TaskModality::Touch,
                    );
                    self.selection.pending = self.selection_press(cx, target, raw.modifiers);
                }
            }
            "interaction.pointer.click" => {
                self.selected_text_click(cx);
                let pending = self.selection.pending.take();
                self.selection_click(cx, target, pending);
                if let Some(link) = point.and_then(|point| super::links::at(cx.pipeline, target, point)) {
                    self.activate_link(cx, target, link.index);
                }
            }
            _ => {}
        }
    }

    fn press_builtins(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        count: u32,
        shift: bool,
        at: Option<Point>,
        modality: TaskModality,
    ) {
        if self.defer_selected_text_press(cx, target, count, shift, at, modality) {
            return;
        }
        if self.window_text_press(cx, target, count, shift, at, modality) {
            return;
        }
        let lands = press_focus(&cx.tree(), target);
        self.set_focus(cx, lands, modality, true);
        let Some(input) = lands.filter(|&f| cx.tree().chain(target).any(|t| t == f)) else { return };
        let Some(point) = at.and_then(|p| cx.tree().to_local(input, p)) else { return };
        let Some(outcome) = self.with_layout(cx, input, |model, layout, t| {
            if modality == TaskModality::Touch {
                model.pointer_tap(point, count, shift, t, &UNICODE, layout)
            } else {
                model.pointer_press(point, count, shift, t, &UNICODE, layout)
            }
        }) else {
            return;
        };
        self.apply(cx, input, outcome, false);
        self.touched(cx, input, modality);
    }

    /// A press built-in ran on `input`: a touch shows its selection
    /// handles, and the input's text session goes to the shell (09 §6.1).
    fn touched(&mut self, cx: &mut Cx<'_, '_>, input: ThingId, modality: TaskModality) {
        self.touch_handles = (modality == TaskModality::Touch).then_some(input);
        cx.out.text_input = Some((input, self.focus_revision));
    }

    /// A touch on the focused input's selected range: the activation of
    /// [`Self::press_builtins`] without moving the range (06 §5.8). The
    /// built-in did its work, so the input is consumed (06 §9.5).
    fn keep_builtins(&mut self, cx: &mut Cx<'_, '_>, input: ThingId) {
        self.set_focus(cx, Some(input), TaskModality::Touch, true);
        cx.out.builtins = true;
        cx.out.consumed = true;
        self.touched(cx, input, TaskModality::Touch);
    }

    /// The focused text input whose selected range a touch at `at` lands
    /// on (06 §5.8 item 2): the point, in the input's local px, is inside
    /// its content box and one of the line rectangles the range is painted
    /// with. It only reads the painted layout; nothing scrolls.
    fn on_selection(&self, cx: &Cx<'_, '_>, target: ThingId, at: Point) -> Option<ThingId> {
        let tree = cx.tree();
        let input = press_focus(&tree, target)
            .filter(|&f| self.focus.focused_thing() == Some(f) && tree.chain(target).any(|t| t == f))?;
        if !self.is_text_input(cx, input) {
            return None;
        }
        let model = self.texts.get(&input).filter(|m| m.preedit().is_none())?;
        let (start, end) = model.selection_range();
        let point = tree.to_local(input, at).filter(|_| start != end)?;
        let (x, y) = (f64::from(point.x), f64::from(point.y));
        let entry = cx.pipeline.entry_of(input)?;
        let content = cx.pipeline.layout.node(entry.node)?.content_box;
        if x < content.x || y < content.y || x >= content.x + content.width || y >= content.y + content.height
        {
            return None;
        }
        let paragraph = cx.pipeline.measurer.as_ref()?.paragraph(entry.node)?;
        let mut display = String::new();
        model.display(&mut display);
        if paragraph.text() != display {
            return None;
        }
        let caret_width = entry.facts.input.as_ref().map_or(2.0, |i| i.caret_width);
        let origin = Point64::new(content.x, content.y);
        let geometry = InputGeometry::new(paragraph, origin, self.text_scroll, caret_width);
        geometry.range_contains(start, end, Point64::new(x, y)).then_some(input)
    }

    /// The text drag-selection moved: the selection extends to the text
    /// under the pointer, taken inside the input's content box; beyond it
    /// the autoscroll moves the text (06 §5.6).
    fn drag_select(&mut self, cx: &mut Cx<'_, '_>, input: ThingId, position: Point) {
        if self.window_text_claim() == Some(input) {
            self.window_text_move(cx, position);
            return;
        }
        if self.focus.focused_thing() != Some(input) {
            return;
        }
        let handle =
            self.text_handle_drag.as_ref().filter(|h| h.thing == input).map(|h| (h.anchor, h.offset));
        let position = handle
            .map_or(position, |(_, offset)| Point { x: position.x - offset.x, y: position.y - offset.y });
        let Some(point) = cx.tree().to_local(input, position) else { return };
        let point = match content_box(cx, input) {
            Some(b) => Point {
                x: point.x.clamp(b.x as f32, (b.x + b.width) as f32),
                y: point.y.clamp(b.y as f32, (b.y + b.height) as f32),
            },
            None => point,
        };
        if let Some(outcome) = self.with_layout(cx, input, |model, layout, t| match handle {
            Some((anchor, _)) => model.pointer_handle(point, anchor, t, &UNICODE, layout),
            None => model.pointer_drag(point, t, &UNICODE, layout),
        }) {
            self.apply(cx, input, outcome, false);
        }
    }

    /// A scroll pan claim moved the pointer by `delta` (S6, 06 §5.6).
    fn pan(&mut self, cx: &mut Cx<'_, '_>, scroller: ThingId, delta: Point) {
        let touch = self.scroll_motion.contact.as_ref().is_some_and(|c| c.pan == Some(scroller));
        self.scroll_delta(
            cx,
            scroller,
            layout::Point::new(-f64::from(delta.x), -f64::from(delta.y)),
            touch,
            None,
        );
    }

    /// The thumb moved `total` px from its press point (S12: the offset
    /// follows proportionally).
    fn drag_thumb(&mut self, cx: &mut Cx<'_, '_>, total: Point) {
        let Some(drag) = self.bar_drag else { return };
        let Some(s) = cx.tree().scroller(drag.scroller) else { return };
        let thickness = scroll_thickness(cx, drag.scroller);
        let along = f64::from(if drag.vertical { total.y } else { total.x });
        let offset = thumb_drag_offset(&s, drag.vertical, drag.start, along, thickness);
        self.scroll_to(cx, drag.scroller, offset, None);
    }

    /// A built-in scroll: the engine-held offset (and zoom) and the bind
    /// leaves they write (schema/00 §9, S4, S6).
    fn scroll_to(
        &mut self,
        cx: &mut Cx<'_, '_>,
        scroller: ThingId,
        offset: layout::Point,
        zoom: Option<f64>,
    ) {
        // Generated momentum takes its owner out while advancing. Any other
        // actual scroll/zoom writer for this scroller supersedes that owner.
        if self.scroll_motion.owner() == Some(scroller) {
            self.scroll_motion.fling = None;
        }
        let offset_one_way = cx.bind_source(scroller, leaf!("scroll.offset")) == BindSource::OneWay;
        cx.bind(scroller, leaf!("scroll.offset"), point_value(offset.x, offset.y));
        if let Some(z) = zoom {
            cx.bind(scroller, leaf!("scroll.zoom.value"), number(z));
        }
        cx.out.scrolls.push(Scrolled { thing: scroller, offset, zoom, offset_one_way });
        cx.out.builtins = true;
        cx.out.consumed = true;
    }

    /// A wheel input (06 §5.10, schema/03 S8): dispatched to the deepest
    /// hit thing (its nearest enabled ancestor, 06 §4.11 item 5), then the
    /// scroll or zoom built-in unless prevented.
    pub fn wheel_input(&mut self, cx: &mut Cx<'_, '_>, input: &WheelInput) {
        self.scroll_motion.fling = None;
        let hit = hit_at(cx.pipeline, input.position);
        cx.modality(Modality::Pointer);
        cx.begin(TaskKind::Input { activation: false });
        let target = hit.and_then(|h| cx.tree().chain(h).find(|&t| cx.tree().active(t)));
        let mut prevented = false;
        if let Some(target) = target {
            // A page is the window's length here: the scroller that takes
            // the wheel is chosen after the dispatch (S8).
            let page = layout::Point::new(cx.env.viewport.width, cx.env.viewport.height);
            let wheel = wheel_delta_px(input, cx.env.scroll_line, page);
            let payload = Payload::default()
                .call("position", point_call(input.position))
                .field("wheel", point_value(wheel.x, wheel.y))
                .field("modifiers", modifiers_value(input.modifiers, cx.os()))
                .field("type", sym("mouse"))
                .thing("target", Some(target))
                .thing("over", hit);
            prevented = cx.dispatch(target, &Event::new("interaction.pointer.wheel"), &payload).prevented;
        }
        // The scrollers it may take route on the sources its handlers left.
        let from: Vec<ThingId> = target.into_iter().chain(self.wheel.latched()).collect();
        let outcome = {
            let tree = cx.sourced(&from);
            self.wheel.wheel(input, cx.t, target, &tree, cx.env.scroll_line, prevented)
        };
        match outcome {
            WheelOutcome::Scroll { scroller, offset } => {
                if input.source == desen_frame::WheelSource::Trackpad {
                    let page = cx.tree().scroller(scroller).map_or(layout::Point::new(0.0, 0.0), |s| {
                        layout::Point::new(s.viewport.width, s.viewport.height)
                    });
                    let mut delta = wheel_delta_px(input, cx.env.scroll_line, page);
                    if input.modifiers.shift && delta.x == 0.0 {
                        delta = layout::Point::new(delta.y, 0.0);
                    }
                    let release = match input.phase {
                        Some(GesturePhase::End) => Some(cx.t),
                        None => Some(cx.t + crate::interaction::constants::WHEEL_SEQUENCE_GAP_MS),
                        _ => None,
                    };
                    self.scroll_delta(cx, scroller, delta, true, release);
                } else {
                    self.scroll_to(cx, scroller, offset, None);
                }
            }
            WheelOutcome::Zoom { scroller, zoom, offset } => self.scroll_to(cx, scroller, offset, Some(zoom)),
            WheelOutcome::Nothing => {}
        }
        if matches!(input.phase, Some(GesturePhase::End | GesturePhase::Cancel))
            && let Some(owner) = from.last().copied()
        {
            self.release_overscroll(cx, owner);
        }
        if prevented
            && input.source == desen_frame::WheelSource::Trackpad
            && let (Some(owner), Some(due)) = (self.wheel.latched(), self.wheel.activity_due(cx.t))
        {
            // The real sequence still received this packet. Only its movement
            // was prevented, so the held camera uses that sequence's deadline.
            self.release_overscroll_at(cx, owner, due);
        }
        self.update_hover(cx, hit);
        self.end_task(cx);
        self.follow_ups(cx);
    }

    /// A trackpad pinch (06 §5.10 item 2, schema/03 C15, S6): each input is
    /// dispatched to the deepest thing hit when the pinch began (its nearest
    /// enabled ancestor, 06 §4.11 item 5) and bubbles; then the zoom
    /// built-in runs unless it was prevented. Rotation drives the same
    /// ordinary rotatable owner as two-contact touch.
    pub fn gesture_input(&mut self, cx: &mut Cx<'_, '_>, input: &GestureInput) {
        match input.kind {
            GestureKind::Pinch => self.pinch(cx, input, false),
            GestureKind::Rotate => self.rotate_gesture(cx, input, false, input.phase == GesturePhase::Cancel),
        }
    }

    /// A pinch: the shell's trackpad gesture, or two touch contacts (06 §5.8
    /// item 4), which never hover.
    fn pinch(&mut self, cx: &mut Cx<'_, '_>, input: &GestureInput, touch: bool) {
        if input.kind != GestureKind::Pinch {
            return;
        }
        let hit = hit_at(cx.pipeline, input.position);
        cx.modality(if touch { Modality::Touch } else { Modality::Pointer });
        cx.begin(TaskKind::Input { activation: false });
        if input.phase == GesturePhase::Begin {
            cx.program.history_input(HistoryInput::Gesture {
                kind: GestureKind::Pinch,
                phase: GesturePhase::Begin,
            });
            let target = hit.and_then(|h| cx.tree().chain(h).find(|&t| cx.tree().active(t)));
            let tree = cx.tree();
            self.pinch.begin(target, &tree);
        }
        self.sync_scroll_activity(cx);
        let scale = f64::from(input.scale);
        let mut prevented = false;
        if let Some(target) = self.pinch.target().filter(|&t| cx.tree().active(t)) {
            let phase = match input.phase {
                GesturePhase::Begin => "start",
                GesturePhase::Change => "change",
                GesturePhase::End | GesturePhase::Cancel => "end",
            };
            let event = Event::new("interaction.gesture.pinch").with("phase", sym(phase));
            let payload =
                Payload::default().call("position", point_call(input.position)).field("scale", number(scale));
            prevented = cx.dispatch(target, &event, &payload).prevented;
        }
        let outcome = {
            let tree = cx.tree();
            self.pinch.pinch(input.phase, scale, input.position, &tree, prevented)
        };
        if let PinchOutcome::Zoom { scroller, zoom, offset } = outcome {
            self.scroll_to(cx, scroller, offset, Some(zoom));
        }
        if matches!(input.phase, GesturePhase::End | GesturePhase::Cancel) {
            cx.program.history_input(HistoryInput::Gesture { kind: GestureKind::Pinch, phase: input.phase });
        }
        if !touch {
            self.update_hover(cx, hit);
        }
        self.end_task(cx);
        self.follow_ups(cx);
    }

    /// A key press, auto-repeat or release (06 §6).
    pub fn key_input(&mut self, cx: &mut Cx<'_, '_>, input: &KeyInput) {
        let press = input.kind == KeyPhase::Down;
        let activation = press && !matches!(input.key.as_str(), "Escape" | "Shift" | "Ctrl" | "Alt" | "Cmd");
        let Some(root) = cx.program.navigation_target(None).or_else(|| cx.tree().root_thing()) else {
            return;
        };
        if sets_keyboard_modality(input) {
            cx.modality(Modality::Keyboard);
            self.focus.modality_changed(true);
        }
        cx.begin(TaskKind::Input { activation });
        self.window.set_modifiers(input.modifiers);
        let focused = self.focused(cx);
        let text_input = focused.is_some_and(|f| self.is_text_input(cx, f));
        let typing = self.editing_thing(cx).is_some();
        let move_target = focused.filter(|&f| {
            !text_input
                && press
                && matches!(input.key.as_str(), "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown")
                && self.editable(cx, f)
                && axis(&cx.leaf(f, leaf!("manipulation.movable.axis"))).is_some()
        });
        let cancelling_gesture = press
            && input.key == "Escape"
            && (self.pointer.active_claim().is_some()
                || self.moving.as_ref().is_some_and(|m| m.key.is_some())
                || self.rotation_target.is_some());
        if !cancelling_gesture {
            let moving_key = self.moving.as_ref().filter(|m| m.key.as_deref() == Some(&input.key));
            if let Some(moving) = moving_key {
                cx.program.history_input(HistoryInput::MoveKey {
                    thing: moving.thing,
                    key: Rc::from(input.key.as_str()),
                    repeat: input.repeat,
                    release: !press,
                });
            } else if let Some(thing) = move_target {
                cx.program.history_input(HistoryInput::MoveKey {
                    thing,
                    key: Rc::from(input.key.as_str()),
                    repeat: input.repeat,
                    release: false,
                });
            } else if let Some(thing) = focused
                && typing
                && press
                && (matches!(input.key.as_str(), "Backspace" | "Delete" | "Enter")
                    || input.text.as_ref().is_some_and(|t| !t.is_empty()))
            {
                cx.program.history_input(HistoryInput::Typing { thing });
            } else {
                cx.program.history_input(HistoryInput::Keyboard);
            }
        }
        // Escape during a claimed gesture ends the gesture and reaches no
        // key (06 §5.6 item 7).
        let mut steps = Vec::new();
        let keyboard_move = self.moving.as_ref().is_some_and(|m| m.key.is_some());
        let rotating_gesture = self.rotation_target.is_some();
        if press
            && input.key == "Escape"
            && (self.pointer.escape(&mut steps) || keyboard_move || rotating_gesture)
        {
            cx.program.history_input(HistoryInput::PointerCancelAll);
            self.window.key_down(input, None);
            self.run_steps(cx, &mut steps, false);
            if keyboard_move {
                self.end_move(cx, true);
            }
            if rotating_gesture {
                self.end_rotate(cx, true);
                self.rotation_target = None;
                self.rotation_value = None;
                self.pinch.end();
                self.touch_pinch = None;
                self.touch_rotation = None;
            }
            cx.out.builtins = true;
            cx.out.consumed = true;
            self.end_task(cx);
            self.follow_ups(cx);
            return;
        }
        let target = if press {
            focused.unwrap_or(root)
        } else {
            match self.window.key_up(input) {
                Some(Some(t))
                    if cx.tree().can_receive(t) && cx.program.navigation_target(Some(t)) == Some(t) =>
                {
                    t
                }
                Some(_) => focused.unwrap_or(root),
                // Its press was never dispatched: neither is the release
                // (06 §6.1 item 1).
                None => {
                    self.end_task(cx);
                    return;
                }
            }
        };
        if press {
            self.window.key_down(input, Some(target));
        }
        let event = Event::new("interaction.keyboard.key")
            .with("name", text(&input.key))
            .with("phase", sym(if press { "press" } else { "release" }));
        let payload = Payload::default()
            .thing("target", Some(target))
            .field("key", text(&input.key))
            .field("physical", text(&input.physical))
            .field("text", input.text.as_deref().map_or(Value::None, text))
            .field("modifiers", modifiers_value(input.modifiers, cx.os()))
            .field("repeat", Value::Boolean(input.repeat));
        let outcome = cx.dispatch_keyboard(target, &event, &payload, typing);
        if !press && self.moving.as_ref().is_some_and(|m| m.key.as_deref() == Some(&input.key)) {
            self.end_move(cx, false);
            cx.out.builtins = true;
            cx.out.consumed = true;
        }
        if !outcome.prevented
            && cx.program.navigation_target(None).is_none_or(|current| current == root)
            && cx.boundary.as_ref().is_none_or(|boundary| boundary.active())
        {
            if press {
                self.key_chain(cx, input, focused, root);
            } else if input.key == "Space" {
                // Space activation clicks on release (06 §6.7 item 3).
                if let Some(armed) = self.space_armed.take()
                    && focused == Some(armed)
                    && cx.tree().can_receive(armed)
                {
                    self.queue.push_back(Next::KeyClick { target: armed, modifiers: input.modifiers });
                    cx.out.builtins = true;
                    cx.out.consumed = true;
                }
            }
        } else if !press && input.key == "Space" {
            self.space_armed = None;
        }
        self.end_task(cx);
        self.follow_ups(cx);
    }

    /// The built-in key chain (06 §6.6) steps of the first engine: 1 text
    /// editing, 2 history, 4 Tab, 5 movable, 8 activation, 10 clipboard chords,
    /// 12 scroll keys.
    fn key_chain(&mut self, cx: &mut Cx<'_, '_>, input: &KeyInput, focused: Option<ThingId>, root: ThingId) {
        // 1. Text editing in the focused input, Enter's commit included. A
        // key it does not consume still ended a running composition, whose
        // value is written before the chain goes on (I3).
        if let Some(thing) = focused.filter(|&f| self.is_text_input(cx, f))
            && let Some(outcome) =
                self.with_layout(cx, thing, |model, layout, t| model.key(input, t, &UNICODE, layout))
        {
            let consumed = outcome.consumed;
            let typing_edit = matches!(input.key.as_str(), "Backspace" | "Delete" | "Enter")
                || input.text.as_ref().is_some_and(|t| !t.is_empty());
            self.apply(cx, thing, outcome, typing_edit);
            if consumed {
                return;
            }
        }
        // 2. A text input consumes its own undo first; otherwise the nearest
        // ancestor with an actual history step receives the command (B1).
        if let Some(command) = history_command(input, cx.os())
            && cx.program.history_key(&cx.pipeline.geometry(), focused.unwrap_or(root), command)
        {
            cx.out.builtins = true;
            cx.out.consumed = true;
            return;
        }
        // 3. A focused link's Enter precedes ordinary activation on every shell.
        if input.key == "Enter"
            && !input.modifiers.alt
            && !input.modifiers.ctrl
            && !input.modifiers.cmd
            && let Some(FocusTarget::Link(thing, stop)) = self.focus.focused()
            && let Some(link) = super::links::visible(cx.pipeline, thing).nth(stop as usize).cloned()
        {
            self.activate_link(cx, thing, link.index);
            cx.out.builtins = true;
            cx.out.consumed = true;
            return;
        }
        // 4. Tab and shift+Tab (06 §7.9).
        if let Some(direction) = tab_direction(input, cx.os()) {
            if let Some(target) = self.window.tab_target(direction) {
                if let Some(target) = target {
                    if target.scope.as_ref() == self.window.scope() {
                        self.set_focus_target(cx, Some(target.target), TaskModality::Keyboard, false);
                    } else {
                        self.window.move_to(
                            target,
                            super::window_focus::Cause {
                                time: cx.t,
                                kind: cx.out.kind,
                                modality: TaskModality::Keyboard,
                            },
                        );
                        self.project_window_focus(cx);
                    }
                    cx.out.builtins = true;
                    cx.out.consumed = true;
                }
                return;
            }
            let next = {
                let tree = cx.tree();
                self.focus.tab(&tree, direction)
            };
            if let Some(next) = next {
                self.set_focus_target(cx, Some(next), TaskModality::Keyboard, false);
                cx.out.builtins = true;
                cx.out.consumed = true;
            }
            return;
        }
        // 5. Movable arrows (M1): one press/repeat sequence, physical axes.
        if let Some(thing) = focused
            && self.move_key(cx, thing, input)
        {
            return;
        }
        if let Some(thing) = focused
            && self.reorder_key(cx, thing, input)
        {
            return;
        }
        // 7. Scope arrows, Home and End precede activation and scrolling.
        if let Some(key) = nav_key(input)
            && let Some(outcome) = self.focus.navigate(&cx.tree(), key)
        {
            if let Some(target) = outcome.target {
                self.set_focus(cx, Some(target), TaskModality::Keyboard, false);
                self.selection_focus(cx, target, input.modifiers, true);
            }
            cx.out.builtins = true;
            cx.out.consumed = true;
            return;
        }
        if self.typeahead_key(cx, input) {
            cx.out.builtins = true;
            cx.out.consumed = true;
            return;
        }
        let selection = focused.is_some_and(|thing| self.selection_key(cx, thing, input));
        // 8. Activation keys (06 §6.7): Enter activates only in the web
        // shell's rule, Space in every shell's (item 7).
        if let Some(f) = focused {
            let text_input = self.is_text_input(cx, f);
            let scroller = cx.pipeline.entry_of(f).is_some_and(|e| e.scroller);
            match activation_press(input, cx.env.shell, text_input, scroller) {
                ActivationPress::Click => {
                    self.queue.push_back(Next::KeyClick { target: f, modifiers: input.modifiers });
                    cx.out.builtins = true;
                    cx.out.consumed = true;
                    return;
                }
                ActivationPress::Arm => {
                    self.space_armed = Some(f);
                    cx.out.builtins = true;
                    cx.out.consumed = true;
                    return;
                }
                ActivationPress::None => {}
            }
        }
        if selection {
            cx.out.builtins = true;
            cx.out.consumed = true;
            return;
        }
        // 9. TX13 Select All acts only when a real window selection exists.
        if self.window_text_select_all(cx, input) {
            return;
        }
        // 10. Clipboard chords (M4, C13): the command joins the queue; its
        // default runs once the queue has dispatched it.
        if let Some(command) = clipboard_command(input, cx.os()) {
            let pasted = input.clipboard.as_ref().and_then(|c| c.text.clone());
            let target = focused.unwrap_or(root);
            let files = input.clipboard.as_ref().map_or(&[][..], |clipboard| clipboard.files.as_slice());
            match self.clipboard_event(cx, command, pasted.as_deref(), files, target) {
                Ok((event, payload)) => cx.enqueue(target, &event, &payload, false),
                Err(error) => cx.out.diagnostics.push(Diagnostic::new(error.code, error.message)),
            }
            return;
        }
        // 11. C20: an otherwise unused Escape closes only an actual
        // overlay, as a separate non-activation follow-up task.
        if input.key == "Escape" && cx.pipeline.input_overlay {
            self.queue.push_back(Next::NavigationBack);
            cx.out.builtins = true;
            cx.out.consumed = true;
            return;
        }
        // 12. Scroll keys (S9), from the focused thing or the root.
        if let Some(key) = scroll_key(input) {
            let found = {
                let tree = cx.tree();
                scroll_key_target(&tree, focused.unwrap_or(root), key)
            };
            if let Some((scroller, offset)) = found {
                self.scroll_to(cx, scroller, offset, None);
            }
        }
    }

    fn move_key(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId, input: &KeyInput) -> bool {
        let Some(axis) = axis(&cx.leaf(thing, leaf!("manipulation.movable.axis"))) else { return false };
        if !self.editable(cx, thing) {
            return false;
        }
        let step = if input.modifiers.shift { MOVE_KEY_STEP_SHIFT_PX } else { MOVE_KEY_STEP_PX };
        let delta = match input.key.as_str() {
            "ArrowLeft" if axis.horizontal() => layout::Point::new(-step, 0.0),
            "ArrowRight" if axis.horizontal() => layout::Point::new(step, 0.0),
            "ArrowUp" if axis.vertical() => layout::Point::new(0.0, -step),
            "ArrowDown" if axis.vertical() => layout::Point::new(0.0, step),
            _ => return false,
        };
        if self.resizing.is_some() || self.moving.as_ref().is_some_and(|m| m.key.is_none()) {
            return false;
        }
        let continuing =
            self.moving.as_ref().is_some_and(|m| m.thing == thing && m.key.as_deref() == Some(&input.key));
        if !continuing {
            self.end_move(cx, false);
            self.start_move(cx, thing, Some(input.key.clone()));
        }
        let Some(mut moving) = self.moving.take() else { return false };
        moving.motion.raw.x += delta.x;
        moving.motion.raw.y += delta.y;
        // Position is the starting centre plus the reported offset; report
        // first to apply axis and bounds, then form the position from it.
        let offset = clamped_move(&moving);
        let Some(d) = vector(cx, thing, offset, Space::World, Space::Viewport) else {
            self.moving = Some(moving);
            return false;
        };
        let position = PayloadCall::Point { x: moving.center.x + d.x, y: moving.center.y + d.y };
        self.report_move(cx, &mut moving, position);
        self.moving = Some(moving);
        cx.out.builtins = true;
        cx.out.consumed = true;
        true
    }

    /// A clipboard command's `manipulation.clipboard.*` event at the focused
    /// thing or the root, with the pasted text (M4). A paste's position is
    /// the pointer's last known one; with none yet, the target's centre
    /// (M4 item 5).
    fn clipboard_event(
        &self,
        cx: &mut Cx<'_, '_>,
        command: ClipboardCommand,
        pasted: Option<&str>,
        files: &[desen_frame::File],
        target: ThingId,
    ) -> crate::eval::EvalResult<(Event, Payload)> {
        let private = if command == ClipboardCommand::Paste {
            cx.program.clipboard_payload(pasted)
        } else {
            Value::None
        };
        let mut payload = Payload::default().field("payload", private);
        if command == ClipboardCommand::Paste {
            let position = self.last_position.map_or_else(|| self.center_of(cx, target), point_call);
            payload = payload
                .field("files", cx.program.input_files(files)?)
                .field("text", pasted.map_or(Value::None, text))
                .call("position", position);
        }
        Ok((Event::new(clipboard_path(command)), payload))
    }

    /// A clipboard command's default in the focused input it went to (M4
    /// items 2–4).
    fn clipboard_default(
        &mut self,
        cx: &mut Cx<'_, '_>,
        command: ClipboardCommand,
        pasted: Option<&str>,
        target: ThingId,
    ) {
        if !self.is_text_input(cx, target) {
            if command == ClipboardCommand::Copy
                && let Some(text) = self.window_text_copy(cx)
            {
                cx.out.requests.push(Request::ClipboardWrite { text });
                cx.out.builtins = true;
                cx.out.consumed = true;
            }
            return;
        }
        let mask = mask_of(cx, target);
        let Some(model) = self.texts.get_mut(&target) else { return };
        model.set_mask(mask.as_deref());
        let outcome = model.clipboard(command, pasted, cx.t, &UNICODE);
        if outcome.selection_changed {
            self.reveal_caret(cx, target);
        }
        self.apply(cx, target, outcome, false);
    }

    /// A clipboard command from the platform's Edit menu or the text's edit
    /// menu (09 §4.4 item 6): the input's own event at the focused thing or
    /// the root, then its default unless prevented.
    pub fn clipboard_input(&mut self, cx: &mut Cx<'_, '_>, input: &ClipboardInput) {
        let Some(root) = cx.tree().root_thing() else { return };
        cx.modality(Modality::Pointer);
        cx.begin(TaskKind::Input { activation: true });
        let target = self.focused(cx).unwrap_or(root);
        let pasted = input.text.as_deref();
        match self.clipboard_event(cx, input.command, pasted, &input.files, target) {
            Ok((event, payload)) => {
                if !cx.dispatch(target, &event, &payload).prevented {
                    self.clipboard_default(cx, input.command, pasted, target);
                }
            }
            Err(error) => cx.out.diagnostics.push(Diagnostic::new(error.code, error.message)),
        }
        self.end_task(cx);
        self.follow_ups(cx);
    }

    pub fn navigation_back(&mut self, cx: &mut Cx<'_, '_>) {
        cx.begin(TaskKind::Input { activation: false });
        self.back_default(cx, None);
        self.end_task(cx);
        self.follow_ups(cx);
    }

    fn back_default(&mut self, cx: &mut Cx<'_, '_>, url: Option<&str>) {
        let Some(target) = cx.program.navigation_target(self.focused(cx)).or_else(|| cx.tree().root_thing())
        else {
            return;
        };
        let outcome = cx.program.dispatch(
            &cx.pipeline.geometry(),
            target,
            &Event::new("navigation.back"),
            &Payload::none(),
        );
        cx.out.consumed |= outcome.prevented;
        if !outcome.prevented {
            cx.out.consumed |= match url {
                Some(url) => cx.program.history_back(&cx.pipeline.geometry(), url),
                None => cx.program.navigate_back(&cx.pipeline.geometry()),
            };
        }
    }

    pub fn history_back(&mut self, cx: &mut Cx<'_, '_>, url: &str) {
        cx.begin(TaskKind::Input { activation: false });
        self.back_default(cx, Some(url));
        self.end_task(cx);
        self.follow_ups(cx);
    }

    pub fn deep_link(&mut self, cx: &mut Cx<'_, '_>, url: &str) {
        cx.begin(TaskKind::Input { activation: false });
        cx.out.consumed |= cx.program.deep_link(&cx.pipeline.geometry(), url);
        self.end_task(cx);
        self.follow_ups(cx);
    }

    /// The `select-all` command (09 §4.4 item 7). Without a token it
    /// selects the focused text input's whole value. One chosen from the
    /// shown edit menu names that menu's token and runs on the menu's target,
    /// which takes the focus first: once, and only while the menu still
    /// stands. A callout then shows again for the new range with a new token
    /// (09 §5.10 item 4). Any other token selects nothing.
    pub fn select_all_input(&mut self, cx: &mut Cx<'_, '_>, token: Option<u64>) {
        cx.begin(TaskKind::Input { activation: false });
        if self.window_text_select_all_input(cx, token) {
            self.end_task(cx);
            return;
        }
        let (target, chosen) = match token {
            None => (self.focused(cx).filter(|&f| self.is_text_input(cx, f)), None),
            Some(token) => {
                let menu = self.menu.take_if(|m| m.token == token);
                let Some(menu) = menu.filter(|m| self.menu_holds(cx, m)) else {
                    self.end_task(cx);
                    return;
                };
                self.set_focus(cx, Some(menu.target), self.focus_modality, false);
                (self.focused(cx).filter(|&f| f == menu.target), Some(menu))
            }
        };
        if let Some(thing) = target
            && let Some(model) = self.texts.get_mut(&thing)
        {
            let outcome = model.select_all(cx.t);
            if outcome.selection_changed {
                self.reveal_caret(cx, thing);
            }
            self.apply(cx, thing, outcome, false);
            if let Some(menu) = chosen.filter(|m| m.kind == EditMenuKind::Callout) {
                self.edit_menu(cx, thing, menu.position, EditMenuKind::Callout);
            }
        }
        self.end_task(cx);
    }

    /// Whether the shown edit menu still stands for its target: no focus
    /// change since it was asked for (also one that came back, or a window
    /// blur), and the target is still a mounted, focusable, editable text
    /// input by its current rows (I1, 09 §5.10). A readonly or secure one
    /// still selects.
    fn menu_holds(&self, cx: &mut Cx<'_, '_>, menu: &ShownMenu) -> bool {
        if menu.window_selection {
            return self.window_text_menu_holds(cx, menu);
        }
        menu.focus_revision == self.focus_revision
            && cx.program.mounted(menu.target).unwrap_or_else(|| cx.pipeline.entry_of(menu.target).is_some())
            && cx.tree().focusable(menu.target)
            && config_of(cx, menu.target).is_some_and(|c| c.editable)
    }

    /// A shell text event (09 §6.2): it edits the focused input, with the
    /// composition events of 06 §6.8.
    pub fn text_input(&mut self, cx: &mut Cx<'_, '_>, event: &TextEvent) {
        let activation = !matches!(event, TextEvent::Compose { .. } | TextEvent::ComposeCancel);
        cx.modality(Modality::Keyboard);
        cx.begin(TaskKind::Input { activation });
        self.focus.modality_changed(true);
        if let Some(thing) = self.focused(cx).filter(|&f| self.is_text_input(cx, f)) {
            let composing = self.texts.get(&thing).is_some_and(|m| m.preedit().is_some());
            let phase = match event {
                TextEvent::Compose { .. } if composing => Some(("update", None)),
                TextEvent::Compose { .. } => Some(("start", None)),
                TextEvent::ComposeEnd { text } => Some(("end", Some(text.clone()))),
                TextEvent::ComposeCancel if composing => Some(("end", Some(String::new()))),
                _ => None,
            };
            let outcome =
                self.with_layout(cx, thing, |model, layout, t| model.text_event(event, t, &UNICODE, layout));
            if let Some(outcome) = outcome {
                self.apply(cx, thing, outcome, true);
            }
            if let Some((phase, ended)) = phase {
                let shown = match (&ended, event) {
                    (Some(t), _) => t.clone(),
                    (None, TextEvent::Compose { text, .. }) => text.clone(),
                    _ => String::new(),
                };
                let composition = Event::new("interaction.keyboard.composition").with("phase", sym(phase));
                cx.dispatch(thing, &composition, &Payload::default().field("text", text(&shown)));
            }
        }
        self.end_task(cx);
        self.follow_ups(cx);
    }

    /// An environment task (07 §12): the program writes the values the
    /// message changed and runs `lifecycle.suspend`, then the task ends
    /// like any other, the focused input catching up with what it wrote.
    pub fn environment_task(&mut self, cx: &mut Cx<'_, '_>, update: &EnvironmentUpdate) {
        if let Some(modality) = update.modality {
            self.focus_modality = task_modality(modality);
        }
        cx.begin(TaskKind::Environment);
        cx.program.environment(&cx.pipeline.geometry(), update);
        self.end_task(cx);
    }

    /// Ends the open task. The emit queue drains, then the focused input
    /// catches up with what the task wrote to its value and rows (I4–I6):
    /// a session this ends commits in the task that ended it (06 §9.3 item
    /// 3). Then the task settles and hands over its effects.
    fn end_task(&mut self, cx: &mut Cx<'_, '_>) {
        self.sync_scroll_activity(cx);
        self.drain(cx);
        self.sync_editing(cx);
        self.catch_up_window_text(cx);
        cx.end();
    }

    /// Dispatches the emit queue until it is empty (06 §4.8 items 3–4). An
    /// ontology event a built-in queued runs its own built-ins, unless it
    /// was prevented, before the rest of the queue (item 2).
    fn drain(&mut self, cx: &mut Cx<'_, '_>) {
        while let Some(queued) = cx.program.drain_emits(&cx.pipeline.geometry()) {
            cx.out.consumed |= queued.outcome.consumed;
            if !queued.outcome.prevented {
                self.queued_builtins(cx, &queued);
            }
        }
    }

    /// The built-ins of a queued ontology event: a clipboard command's
    /// default (M4); `input.commit` has none (06 §9.3 item 1).
    fn queued_builtins(&mut self, cx: &mut Cx<'_, '_>, queued: &QueuedEvent) {
        let command = match queued.event.path {
            "manipulation.clipboard.copy" => ClipboardCommand::Copy,
            "manipulation.clipboard.cut" => ClipboardCommand::Cut,
            "manipulation.clipboard.paste" => ClipboardCommand::Paste,
            _ => return,
        };
        let pasted = match queued.payload.get("text") {
            Some(Field::Value(Value::Text(pasted))) => Some(pasted.clone()),
            _ => None,
        };
        self.clipboard_default(cx, command, pasted.as_deref(), queued.target);
    }

    /// Runs the queued follow-up tasks, first in first out (07 §3.3).
    fn follow_ups(&mut self, cx: &mut Cx<'_, '_>) {
        while let Some(next) = self.queue.pop_front() {
            match next {
                Next::Pointer(FollowUp::Click { event, builtins, double_click }) => {
                    let Some(target) = cx.tree().chain(event.target).find(|&t| cx.tree().can_receive(t))
                    else {
                        continue;
                    };
                    let event = PointerEvent { target, ..event };
                    cx.begin(TaskKind::FollowUp { activation: true });
                    let (name, payload) = pointer_event(&event, cx.os());
                    let outcome = cx.dispatch(target, &name, &payload);
                    let pending = self.selection.pending.take();
                    if builtins && !outcome.prevented {
                        self.selected_text_click(cx);
                        self.selection_click(cx, target, pending);
                        if let Some(link) = super::links::at(cx.pipeline, target, event.position) {
                            self.activate_link(cx, target, link.index);
                        }
                    }
                    self.end_task(cx);
                    if double_click {
                        self.queue.push_back(Next::DoubleClick(event));
                    }
                }
                Next::Pointer(FollowUp::Tap { event, builtins }) => {
                    let Some(target) = cx.tree().chain(event.target).find(|&t| cx.tree().can_receive(t))
                    else {
                        continue;
                    };
                    let event = PointerEvent { target, ..event };
                    cx.begin(TaskKind::FollowUp { activation: true });
                    // A tap that takes focus from an editing input commits
                    // after the press and before the tap (06 §9.3 item 4).
                    self.committed = None;
                    if builtins && let Some(editing) = self.editing_thing(cx) {
                        let tree = cx.tree();
                        let lands = if tree.active(target) { press_focus(&tree, target) } else { None };
                        if lands != Some(editing) {
                            self.commit_leave(cx, editing);
                            self.committed = Some(editing);
                        }
                    }
                    let (name, payload) = pointer_event(&event, cx.os());
                    let prevented = cx.dispatch(target, &name, &payload).prevented;
                    if builtins && !prevented {
                        if self.window_text_touch_tap(cx, target, event.position, event.modifiers) {
                            self.end_task(cx);
                            continue;
                        }
                        self.selection.pending = self.selection_press(cx, target, event.modifiers);
                        // One tap on the focused input's selected range keeps
                        // it and asks for its callout (06 §5.8 item 2).
                        let single = event.count == 1 && !event.modifiers.shift;
                        match single.then(|| self.on_selection(cx, target, event.position)).flatten() {
                            Some(input) => {
                                self.keep_builtins(cx, input);
                                self.queue.push_back(Next::Context {
                                    position: event.position,
                                    button: PointerButton::Primary,
                                    pointer_type: event.pointer_type,
                                    modifiers: event.modifiers,
                                    kind: EditMenuKind::Callout,
                                    origin: Some(target),
                                });
                            }
                            None => self.press_builtins(
                                cx,
                                target,
                                event.count,
                                event.modifiers.shift,
                                Some(event.position),
                                TaskModality::Touch,
                            ),
                        }
                    }
                    self.end_task(cx);
                }
                Next::Pointer(FollowUp::LongPress { event, builtins }) => {
                    self.text_handle_drag = None;
                    let Some(target) = cx.tree().chain(event.target).find(|&t| cx.tree().can_receive(t))
                    else {
                        continue;
                    };
                    let event = PointerEvent { target, ..event };
                    cx.begin(TaskKind::FollowUp { activation: true });
                    // On the focused input's selected range a long press keeps
                    // the range; elsewhere it selects the word (06 §5.8 item 3.2).
                    let ordinary = builtins && self.window_text_long_press(cx, target, event.position);
                    if builtins
                        && !ordinary
                        && press_focus(&cx.tree(), target).is_some_and(|input| self.is_text_input(cx, input))
                    {
                        match self.on_selection(cx, target, event.position) {
                            Some(input) => self.keep_builtins(cx, input),
                            None => self.press_builtins(
                                cx,
                                target,
                                2,
                                false,
                                Some(event.position),
                                TaskModality::Touch,
                            ),
                        }
                    }
                    let (name, payload) = pointer_event(&event, cx.os());
                    let prevented = cx.dispatch(target, &name, &payload).prevented;
                    if builtins && !prevented {
                        self.queue.push_back(Next::Context {
                            position: event.position,
                            button: PointerButton::Primary,
                            pointer_type: event.pointer_type,
                            modifiers: event.modifiers,
                            kind: EditMenuKind::Callout,
                            origin: Some(target),
                        });
                    }
                    self.end_task(cx);
                }
                Next::DoubleClick(event) => {
                    if !cx.tree().can_receive(event.target) {
                        continue;
                    }
                    cx.begin(TaskKind::FollowUp { activation: true });
                    let (_, payload) = pointer_event(&event, cx.os());
                    cx.dispatch(event.target, &Event::new("interaction.pointer.double-click"), &payload);
                    self.end_task(cx);
                }
                Next::Pointer(FollowUp::Context { position, button, pointer_type, modifiers }) => {
                    self.queue.push_front(Next::Context {
                        position,
                        button,
                        pointer_type,
                        modifiers,
                        kind: EditMenuKind::Menu,
                        origin: None,
                    });
                }
                Next::Context { position, button, pointer_type, modifiers, kind, origin } => {
                    // `over` is the thing under the position now. A touch
                    // gesture's context still goes to that gesture's target,
                    // and drops once it no longer receives events; a
                    // secondary press's goes to `over` (06 §5.1 item 5, §5.2).
                    let over = hit_at(cx.pipeline, position);
                    let target = match origin {
                        Some(origin) if cx.tree().can_receive(origin) => origin,
                        Some(_) => continue,
                        None => match over {
                            Some(over) => over,
                            None => continue,
                        },
                    };
                    cx.begin(TaskKind::FollowUp { activation: true });
                    let payload = Payload::default()
                        .call("position", point_call(position))
                        .field("button", sym(button_name(button)))
                        .field("type", sym(type_name(pointer_type)))
                        .field("modifiers", modifiers_value(modifiers, cx.os()))
                        .thing("target", Some(target))
                        .thing("over", over);
                    let outcome = cx.dispatch(target, &Event::new("interaction.pointer.context"), &payload);
                    if !outcome.prevented {
                        self.edit_menu(cx, target, position, kind);
                    }
                    self.end_task(cx);
                }
                Next::NavigationBack | Next::Pointer(FollowUp::NavigationBack) => {
                    cx.begin(TaskKind::FollowUp { activation: false });
                    self.back_default(cx, None);
                    self.end_task(cx);
                }
                Next::KeyClick { target, modifiers } => {
                    if !cx.tree().can_receive(target) {
                        continue;
                    }
                    // P1: a click sent to the thing without hit-testing.
                    cx.begin(TaskKind::FollowUp { activation: true });
                    let payload = Payload::default()
                        .call("position", self.center_of(cx, target))
                        .call("delta", PayloadCall::Delta { from: (0.0, 0.0), to: (0.0, 0.0) })
                        .field("button", sym("primary"))
                        .field("type", sym("keyboard"))
                        .field("pressure", number(0.0))
                        .field("modifiers", modifiers_value(modifiers, cx.os()))
                        .thing("target", Some(target))
                        .thing("over", Some(target))
                        .field("count", number(1.0));
                    cx.dispatch(target, &Event::new("interaction.pointer.click"), &payload);
                    self.end_task(cx);
                }
            }
        }
    }

    // --- hover, capture and pressed (06 §4.13, schema/03 rows) -------------

    fn active_scrollers(&self, cx: &Cx<'_, '_>) -> Vec<ThingId> {
        let claim = self.pointer.active_claim().and_then(|claim| match claim.kind {
            ClaimKind::ScrollPan => Some(claim.thing),
            ClaimKind::Scrollbar => self.bar_drag.map(|drag| drag.scroller),
            _ => None,
        });
        let tree = cx.tree();
        let mut active: Vec<_> =
            [self.wheel.active(cx.t), self.pinch.scroller(), claim, self.scroll_motion.owner()]
                .into_iter()
                .flatten()
                .filter(|&thing| tree.active(thing) && tree.scroller(thing).is_some())
                .collect();
        active.sort_unstable();
        active.dedup();
        active
    }

    pub(super) fn sync_scroll_activity(&mut self, cx: &mut Cx<'_, '_>) {
        let active = self.active_scrollers(cx);
        write_set(cx, "scroll.active", &self.written.scroll_active, &active);
        self.written.scroll_active = active;
        let momentum = self
            .scroll_motion
            .owner()
            .or_else(|| self.wheel.momentum(cx.t))
            .filter(|&thing| cx.tree().active(thing) && cx.tree().scroller(thing).is_some());
        if self.written.scroll_momentum != momentum {
            if let Some(previous) = self.written.scroll_momentum {
                cx.readout(previous, "scroll.momentum", Value::Boolean(false));
            }
            if let Some(current) = momentum {
                cx.readout(current, "scroll.momentum", Value::Boolean(true));
            }
            self.written.scroll_momentum = momentum;
        }
    }

    /// Expires a wheel sequence against message/frame time, even when
    /// the pointer has not moved. Only a changed readout opens a task.
    pub(super) fn refresh_scroll_activity(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        let moving = self.scroll_motion.fling.is_some_and(|fling| cx.t > fling.at);
        let momentum = self
            .scroll_motion
            .owner()
            .or_else(|| self.wheel.momentum(cx.t))
            .filter(|&thing| cx.tree().active(thing) && cx.tree().scroller(thing).is_some());
        if !moving
            && self.active_scrollers(cx) == self.written.scroll_active
            && momentum == self.written.scroll_momentum
        {
            return false;
        }
        cx.begin(TaskKind::FollowUp { activation: false });
        self.advance_scroll_motion(cx);
        self.end_task(cx);
        true
    }

    pub(super) fn scroll_activity_due(&self, t: f64) -> Option<f64> {
        self.wheel.activity_due(t)
    }

    /// Hover at the pointer: `leave`s deepest first, then `enter`s
    /// outermost first, each at its own thing, with the readouts.
    fn update_hover(&mut self, cx: &mut Cx<'_, '_>, hit: Option<ThingId>) {
        self.hit = hit;
        let mut leaves = Vec::new();
        let mut enters = Vec::new();
        {
            let tree = cx.tree();
            self.hover.update(hit, self.position.is_some(), &tree, &mut leaves, &mut enters);
        }
        let position = self.position.unwrap_or_default();
        for (things, phase) in [(&leaves, "leave"), (&enters, "enter")] {
            for &thing in things.iter() {
                cx.readout(thing, "interaction.pointer.hovered", Value::Boolean(phase == "enter"));
                let payload = Payload::default()
                    .call("position", point_call(position))
                    .field("type", sym("mouse"))
                    .field("pressure", number(0.0))
                    .field("modifiers", modifiers_value(self.window.modifiers(), cx.os()))
                    .thing("target", Some(thing));
                let event = Event::new("interaction.pointer.hover").with("phase", sym(phase));
                cx.dispatch(thing, &event, &payload);
            }
        }
        self.written.hovered.retain(|t| !leaves.contains(t));
        self.written.hovered.extend(enters);
    }

    /// `captured` along the capture target's chain and `pressed` where the
    /// pointer is over it (schema/03 rows).
    fn update_capture(&mut self, cx: &mut Cx<'_, '_>, hit: Option<ThingId>) {
        let tree = cx.tree();
        let captured: Vec<ThingId> = self
            .pointer
            .capture_target()
            .map(|c| tree.chain(c).filter(|&t| tree.active(t)).collect())
            .unwrap_or_default();
        let under: Vec<ThingId> = hit.map(|h| tree.chain(h).collect()).unwrap_or_default();
        let pressed: Vec<ThingId> = captured.iter().copied().filter(|t| under.contains(t)).collect();
        let old_captured = std::mem::replace(&mut self.written.captured, captured.clone());
        let old_pressed = std::mem::replace(&mut self.written.pressed, pressed.clone());
        write_set(cx, "interaction.pointer.captured", &old_captured, &captured);
        write_set(cx, "interaction.pointer.pressed", &old_pressed, &pressed);
    }

    // --- focus ------------------------------------------------------------

    fn focus_valid(&self, cx: &Cx<'_, '_>) -> bool {
        match self.focus.focused() {
            None => true,
            Some(FocusTarget::Thing(thing)) => cx.tree().focusable(thing),
            Some(FocusTarget::Link(thing, stop)) => stop < cx.tree().link_stops(thing),
        }
    }

    pub(super) fn focused_run(&self, pipeline: &Pipeline) -> Option<(ThingId, usize)> {
        match self.window.focused() {
            Some(FocusTarget::Link(thing, stop)) => {
                super::links::visible(pipeline, thing).nth(stop as usize).map(|link| (thing, link.index))
            }
            _ => None,
        }
    }

    fn activate_link(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId, index: usize) {
        if !cx.tree().can_receive(thing) || self.is_text_input(cx, thing) {
            return;
        }
        let text = cx.leaf(thing, leaf!("content.text.value"));
        let count = match text {
            Value::Text(t) => crate::unicode::graphemes(&t).count(),
            _ => 0,
        };
        let runs = cx.leaf(thing, leaf!("content.text.runs"));
        let Some(link) = super::links::read(&runs, count).into_iter().find(|link| link.index == index) else {
            return;
        };
        let payload = Payload::default()
            .field("url", Value::Text(link.url.clone()))
            .field("start", number(link.start as f64))
            .field("end", number(link.end as f64));
        let outcome = cx.dispatch(thing, &Event::new("content.text.link"), &payload);
        if !outcome.prevented
            && link.url.split_once(':').is_some_and(|(scheme, _)| {
                ["https", "mailto", "tel"].iter().any(|s| scheme.eq_ignore_ascii_case(s))
            })
        {
            cx.out.builtins = true;
            cx.out.requests.push(Request::OpenUrl { url: link.url.to_string() });
        }
    }

    /// All ordinary semantics targets use the same task and native built-ins.
    pub(super) fn assist_node(&mut self, cx: &mut Cx<'_, '_>, input: &AssistInput, target: Option<ThingId>) {
        let Some(thing) = target.filter(|thing| cx.tree().can_receive(*thing)) else {
            return;
        };
        if let AssistAction::Invoke(name) = &input.action {
            if !super::semantics::custom_actions(cx.leaf(thing, leaf!("accessibility.actions.custom")))
                .iter()
                .any(|a| a.name == *name)
            {
                return;
            }
        }
        self.focus_modality = TaskModality::Assistive;
        self.focus.modality_changed(false);
        let activation = matches!(
            input.action,
            AssistAction::Activate
                | AssistAction::Increment
                | AssistAction::Decrement
                | AssistAction::Invoke(_)
        );
        cx.begin(TaskKind::Input { activation });
        let path = match input.action {
            AssistAction::Activate => "accessibility.actions.activate",
            AssistAction::Focus => "accessibility.actions.focus",
            AssistAction::Increment => "accessibility.actions.increment",
            AssistAction::Decrement => "accessibility.actions.decrement",
            AssistAction::Dismiss => "accessibility.actions.dismiss",
            AssistAction::ScrollForward => "accessibility.actions.scroll-forward",
            AssistAction::ScrollBackward => "accessibility.actions.scroll-backward",
            AssistAction::ScrollIntoView => "accessibility.actions.scroll-into-view",
            AssistAction::Invoke(_) => "accessibility.actions.invoke",
        };
        let payload = match &input.action {
            AssistAction::Invoke(name) => Payload::none().field("name", text(name)),
            _ => Payload::none(),
        };
        // Assistive action events never bubble into the host. Their synthesized
        // pointer/key defaults below retain ordinary native capture and bubble.
        let outcome = cx.program.dispatch(&cx.pipeline.geometry(), thing, &Event::new(path), &payload);
        cx.out.consumed |= outcome.consumed;
        if !outcome.prevented {
            if matches!(
                input.action,
                AssistAction::Activate | AssistAction::Increment | AssistAction::Decrement
            ) && cx.tree().focusable(thing)
            {
                self.set_focus(cx, Some(thing), TaskModality::Assistive, false);
                cx.out.builtins = true;
                cx.out.consumed = true;
            }
            match &input.action {
                AssistAction::Focus => {
                    if let Some(target) = self.focus.resolve_request(&cx.tree(), thing) {
                        self.set_focus(cx, Some(target), TaskModality::Assistive, false);
                        cx.out.builtins = true;
                        cx.out.consumed = true;
                    }
                }
                AssistAction::Activate if !self.is_text_input(cx, thing) => {
                    let bounds = cx
                        .pipeline
                        .entry_of(thing)
                        .and_then(|entry| cx.pipeline.painted_bounds(thing, entry.node).ok());
                    if let Some(bounds) = bounds {
                        let at = Point {
                            x: (bounds.x + bounds.width / 2.0) as f32,
                            y: (bounds.y + bounds.height / 2.0) as f32,
                        };
                        let modifiers = self.window.modifiers();
                        let payload = Payload::default()
                            .call("position", point_call(at))
                            .call(
                                "delta",
                                PayloadCall::Delta {
                                    from: (at.x.into(), at.y.into()),
                                    to: (at.x.into(), at.y.into()),
                                },
                            )
                            .field("type", sym("assistive"))
                            .field("button", sym("primary"))
                            .field("count", number(1.0))
                            .field("pressure", number(0.0))
                            .field("modifiers", modifiers_value(modifiers, cx.os()))
                            .field("cancelled", Value::Boolean(false))
                            .field("moved", Value::Boolean(false))
                            .thing("target", Some(thing))
                            .thing("over", Some(thing));
                        let press = cx.dispatch(
                            thing,
                            &Event::new("interaction.pointer.press").with("button", sym("primary")),
                            &payload,
                        );
                        let selection =
                            if press.prevented { None } else { self.selection_press(cx, thing, modifiers) };
                        // Focus moved only in the Assist default above; a
                        // synthesized press never moves it a second time.
                        self.drain(cx);
                        cx.dispatch(
                            thing,
                            &Event::new("interaction.pointer.release").with("button", sym("primary")),
                            &payload,
                        );
                        self.drain(cx);
                        let click = cx.dispatch(thing, &Event::new("interaction.pointer.click"), &payload);
                        if !press.prevented && !click.prevented {
                            self.selection_click(cx, thing, selection);
                            if let Some(link) = super::links::at(cx.pipeline, thing, at) {
                                self.activate_link(cx, thing, link.index);
                            }
                        }
                        cx.out.builtins = true;
                        cx.out.consumed = true;
                    }
                }
                AssistAction::Increment | AssistAction::Decrement => {
                    let horizontal = assist_horizontal(cx, thing);
                    let forward = matches!(input.action, AssistAction::Increment);
                    let key = match (horizontal, forward) {
                        (true, true) => "ArrowRight",
                        (true, false) => "ArrowLeft",
                        (false, true) => "ArrowUp",
                        (false, false) => "ArrowDown",
                    };
                    self.assist_keys(cx, thing, key);
                    cx.out.builtins = true;
                    cx.out.consumed = true;
                }
                AssistAction::Dismiss => {
                    if let Some(target) = self
                        .focused(cx)
                        .or_else(|| cx.program.navigation_target(None))
                        .or_else(|| cx.tree().root_thing())
                    {
                        self.assist_keys(cx, target, "Escape");
                        cx.out.builtins = true;
                        cx.out.consumed = true;
                    }
                }
                AssistAction::ScrollForward | AssistAction::ScrollBackward => {
                    if let Some(scroller) = cx.tree().scroller(thing) {
                        let sign =
                            if matches!(input.action, AssistAction::ScrollForward) { 1.0 } else { -1.0 };
                        let step = crate::interaction::constants::SCROLL_PAGE_FRACTION;
                        let delta = if scroller.axis.vertical() {
                            layout::Point::new(0.0, sign * step * scroller.viewport.height / scroller.zoom)
                        } else {
                            layout::Point::new(sign * step * scroller.viewport.width / scroller.zoom, 0.0)
                        };
                        self.scroll_to(cx, thing, scroller.scrolled_by(delta), None);
                    }
                }
                AssistAction::ScrollIntoView => {
                    self.reveal = Some(FocusTarget::Thing(thing));
                    cx.out.builtins = true;
                    cx.out.consumed = true;
                }
                _ => {}
            }
        }
        self.end_task(cx);
        self.follow_ups(cx);
    }
    fn assist_keys(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId, name: &str) {
        for phase in [KeyPhase::Down, KeyPhase::Up] {
            let input = KeyInput {
                kind: phase,
                key: name.into(),
                physical: name.into(),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            };
            let event = Event::new("interaction.keyboard.key")
                .with("name", text(name))
                .with("phase", sym(if phase == KeyPhase::Down { "press" } else { "release" }));
            let payload = Payload::default()
                .thing("target", Some(thing))
                .field("key", text(name))
                .field("physical", text(name))
                .field("text", Value::None)
                .field("repeat", Value::Boolean(false))
                .field("modifiers", modifiers_value(input.modifiers, cx.os()));
            let outcome = cx.dispatch_keyboard(thing, &event, &payload, self.editing_thing(cx).is_some());
            if phase == KeyPhase::Down
                && !outcome.prevented
                && let Some(root) = cx.program.navigation_target(None).or_else(|| cx.tree().root_thing())
            {
                self.key_chain(cx, &input, Some(thing), root);
            }
        }
    }

    pub(super) fn assist_link(
        &mut self,
        cx: &mut Cx<'_, '_>,
        input: &AssistInput,
        target: Option<(ThingId, usize)>,
    ) {
        let Some((thing, index)) = target else {
            return;
        };
        if !cx.tree().can_receive(thing) {
            return;
        }
        cx.begin(TaskKind::Input { activation: input.action == AssistAction::Activate });
        match input.action {
            AssistAction::Activate => {
                self.activate_link(cx, thing, index);
                cx.out.builtins = true;
                cx.out.consumed = true;
            }
            AssistAction::Focus => {
                if let Some(stop) =
                    super::links::visible(cx.pipeline, thing).position(|link| link.index == index)
                {
                    self.set_focus_target(
                        cx,
                        Some(FocusTarget::Link(thing, stop as u32)),
                        TaskModality::Assistive,
                        false,
                    );
                    cx.out.builtins = true;
                    cx.out.consumed = true;
                }
            }
            _ => {}
        }
        self.end_task(cx);
        self.follow_ups(cx);
    }

    fn focused(&self, cx: &Cx<'_, '_>) -> Option<ThingId> {
        self.window.focused().map(FocusTarget::thing).filter(|&f| {
            cx.pipeline.entry_of(f).is_some() && cx.program.navigation_target(Some(f)) == Some(f)
        })
    }

    fn is_text_input(&self, cx: &Cx<'_, '_>, thing: ThingId) -> bool {
        cx.pipeline.entry_of(thing).is_some_and(|e| e.facts.input.is_some())
    }

    /// The focused input while it edits (`content.text.editing`): its model
    /// holds the rows as the last catch-up read them, which is as the task
    /// that wrote them left them, not as the last layout did.
    fn editing_thing(&self, cx: &Cx<'_, '_>) -> Option<ThingId> {
        let focused = self.focused(cx).filter(|&f| self.is_text_input(cx, f))?;
        self.texts.get(&focused).is_some_and(TextInput::editing).then_some(focused)
    }

    /// Focus leaves the input, in whatever task moved it (I4, 06 §9.3 item
    /// 7): a running composition enters the value through the input
    /// pipeline, and the value and selection are written. The leave commit
    /// comes back for the caller to deliver after that, where its task
    /// puts it.
    fn leave_session(&mut self, cx: &mut Cx<'_, '_>, input: ThingId) -> Option<Commit> {
        let mask = mask_of(cx, input);
        let model = self.texts.get_mut(&input)?;
        model.set_mask(mask.as_deref());
        let mut outcome = model.focus_lost(cx.t, &UNICODE);
        let commit = outcome.commit.take();
        self.apply(cx, input, outcome, false);
        if commit.is_some() {
            cx.readout(input, "input.validation.touched", Value::Boolean(true));
        }
        commit
    }

    /// The leave commit of a press that takes focus from the input (I4,
    /// 06 §9.3 item 4): its session ends, and `input.commit` is dispatched
    /// and its emits drained before the press. The focus stays until the
    /// press's own built-ins move it.
    fn commit_leave(&mut self, cx: &mut Cx<'_, '_>, input: ThingId) {
        let commit = self.leave_session(cx, input);
        if let Some(model) = self.texts.get_mut(&input) {
            model.focus_gained(cx.t, true);
        }
        if let Some(commit) = commit {
            let (event, payload) = commit_event(&commit);
            cx.dispatch(input, &event, &payload);
            self.drain(cx);
        }
    }

    /// Moves focus (06 §7): the old input's session ends with its leave
    /// commit, the focus readouts follow, and a newly focused text input
    /// opens its editing model.
    pub(super) fn set_focus(
        &mut self,
        cx: &mut Cx<'_, '_>,
        next: Option<ThingId>,
        modality: TaskModality,
        by_pointer: bool,
    ) {
        self.set_focus_target(cx, next.map(FocusTarget::Thing), modality, by_pointer);
    }

    fn set_focus_target(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: Option<FocusTarget<ThingId>>,
        modality: TaskModality,
        by_pointer: bool,
    ) {
        if target.is_some() && !self.window.enabled() {
            return;
        }
        let next = target.map(FocusTarget::thing);
        if next.is_some_and(|thing| self.is_text_input(cx, thing)) {
            self.clear_window_text(cx, true);
        }
        self.window.set(target, super::window_focus::Cause { time: cx.t, kind: cx.out.kind, modality });
        let old_target = self.focus.focused();
        let old = self.focus.focused_thing();
        {
            let tree = cx.tree();
            self.focus.set(&tree, target, modality);
            self.typeahead.retain(|&scope, _| next.is_some_and(|next| contains(&tree, scope, next)));
            if let Some(next) = next {
                self.focus_chain = tree.chain(next).map(|id| (id, tree.scope(id))).collect();
            }
        }
        if old_target != self.focus.focused() {
            self.focus_revision = self.focus_revision.wrapping_add(1);
        }
        // Every focus move but a press's own shows the thing (06 §7.8).
        if !by_pointer && next.is_some() {
            self.reveal = self.focus.focused();
        }
        if old != next {
            self.touch_handles = None;
            self.text_handle_drag = None;
            self.selected_text_press = None;
            cx.program.history_input(HistoryInput::Boundary);
            if let Some(old) = old
                && let Some(commit) = self.leave_session(cx, old)
                && self.committed != Some(old)
                && cx.program.mounted(old).unwrap_or_else(|| cx.pipeline.entry_of(old).is_some())
            {
                queue_commit(cx, old, &commit, !cx.tree().focusable(old));
            }
            if let Some(next) = next
                && self.is_text_input(cx, next)
            {
                self.open_model(cx, next, by_pointer);
            }
        }
        self.write_focus(cx);
    }

    fn typeahead_key(&mut self, cx: &mut Cx<'_, '_>, input: &KeyInput) -> bool {
        let Some(text) = input.text.as_deref().filter(|text| crate::unicode::grapheme_count(text) == 1)
        else {
            return false;
        };
        if input.modifiers.alt || input.modifiers.ctrl || input.modifiers.cmd {
            return false;
        }
        let Some(focused) = self.focus.focused_thing() else { return false };
        let mut at = Some(focused);
        while let Some(id) = at {
            let tree = cx.tree();
            if let Some(scope) = tree.scope(id) {
                let mut members = Vec::new();
                Focus::members(&tree, id, &mut members);
                let position = members.iter().position(|&member| contains(&tree, member, focused));
                if scope.typeahead && (id == focused || position.is_some()) {
                    let (buffer, last) = self.typeahead.entry(id).or_default();
                    if cx.t - *last >= TYPEAHEAD_RESET_MS {
                        buffer.clear();
                    }
                    if text == " " && buffer.is_empty() {
                        return false;
                    }
                    buffer.push_str(text);
                    *last = cx.t;
                    let query = fold_text(buffer);
                    let mut graphemes = crate::unicode::graphemes(&query).map(|(_, text)| text);
                    let first = graphemes.next().unwrap_or("");
                    let repeated = !first.is_empty() && graphemes.all(|g| g == first);
                    let prefix = if repeated { first } else { &query };
                    let start = position.map_or(0, |position| if repeated { position + 1 } else { position });
                    let mut target = None;
                    for offset in 0..members.len() {
                        let member = members[(start + offset) % members.len()];
                        if fold_text(&focus_name(cx, member)).starts_with(prefix) {
                            target = Some(member);
                            break;
                        }
                    }
                    if let Some(target) = target {
                        self.set_focus(cx, Some(target), TaskModality::Keyboard, false);
                        self.selection_focus(cx, target, input.modifiers, false);
                    }
                    return true;
                }
                if scope.trap {
                    return false;
                }
            }
            at = FocusTree::parent(&tree, id);
        }
        false
    }

    /// Deferred requests run once after the task's first layout pass
    /// (06 §7.2), after the layout sync writes (07 §7.3).
    pub(super) fn layout_focus(&mut self, cx: &mut Cx<'_, '_>) {
        self.sync_assistive_cursor(cx);
        self.selection_reconcile(cx);
        self.reconcile_drop(cx);
        let closed_scopes: BTreeMap<_, _> =
            cx.program.take_closed_focus_scopes().into_iter().map(|scope| (scope.scope, scope)).collect();
        let modality = self.focus_modality;
        let root = cx.tree().root_thing();
        let overlay_opened = root != self.destination_root
            && cx.pipeline.input_overlay
            && root.is_some_and(|id| !self.focus_shown.contains_key(&id));
        if root != self.destination_root {
            if let Some(old) = self.destination_root {
                self.destination_focus.insert(old, self.focus.focused());
            }
            self.destination_focus.retain(|&root, _| {
                cx.program.mounted(root).unwrap_or_else(|| cx.pipeline.entry_of(root).is_some())
            });
            let saved = root.and_then(|root| self.destination_focus.get(&root).copied()).flatten();
            let saved = saved.filter(|target| match *target {
                FocusTarget::Thing(thing) => cx.tree().focusable(thing),
                FocusTarget::Link(thing, stop) => stop < cx.tree().link_stops(thing),
            });
            self.set_focus_target(cx, saved, modality, false);
            self.destination_root = root;
        }
        let closed = self.focus_chain.iter().rev().find_map(|&(id, scope)| {
            let scope = scope?;
            let restore = closed_scopes.get(&id).map(|closed| closed.restore).unwrap_or_else(|| {
                cx.pipeline.entry_of(id).and_then(|entry| entry.facts.focus_scope).unwrap_or(scope).restore
            });
            (!cx.tree().shown(id)).then_some(ClosedScope { scope: id, restore })
        });
        let lost = !self.focus_valid(cx);
        if lost || closed.is_some() {
            let parent = self
                .focus_chain
                .iter()
                .skip(1)
                .find_map(|&(id, _)| cx.pipeline.entry_of(id).is_some().then_some(id));
            let next = self.focus.resolve_loss(&cx.tree(), closed, parent);
            self.set_focus(cx, next, modality, false);
        }
        let revision = cx.pipeline.focus_revision();
        if self.focus_observed != Some(revision) {
            let mut shown = Vec::with_capacity(cx.pipeline.entries.len());
            let mut autofocus = Vec::new();
            let mut values = BTreeMap::new();
            let mut changed = Vec::new();
            for entry in &cx.pipeline.entries {
                #[cfg(test)]
                FOCUS_OBSERVATION_WORK.with(|work| work.set(work.get() + 1));
                let id = entry.thing;
                shown.push((id, entry.facts.shown));
                if entry.facts.shown && entry.facts.autofocus && self.focus_shown.get(&id) != Some(&true) {
                    autofocus.push(id);
                }
                if let Some(value) = entry.facts.focused {
                    values.insert(id, value);
                    if self.focus_values.get(&id).copied().unwrap_or(false) != value {
                        changed.push((id, value));
                    }
                }
            }
            self.focus_shown.retain(|&thing, _| {
                cx.program.mounted(thing).unwrap_or_else(|| cx.pipeline.entry_of(thing).is_some())
            });
            self.focus_values.retain(|&thing, _| {
                cx.program.mounted(thing).unwrap_or_else(|| cx.pipeline.entry_of(thing).is_some())
            });
            self.focus_shown.extend(shown);
            self.focus_values.extend(values);
            self.focus_observed = Some(revision);
            if overlay_opened
                && !cx.pipeline.entries.iter().enumerate().any(|(index, entry)| {
                    cx.pipeline.input_allowed(index) && entry.facts.shown && entry.facts.autofocus
                })
            {
                autofocus.extend(root);
            }
            for id in autofocus {
                let tree = cx.tree();
                let target = match tree.scope(id).filter(|scope| scope.trap) {
                    Some(scope) => self.focus.entry_member(&tree, id, &scope),
                    None => self.focus.resolve_request(&tree, id),
                };
                if let Some(target) = target {
                    self.set_focus(cx, Some(target), modality, false);
                }
            }
            for (id, value) in changed {
                if value {
                    if let Some(target) = self.focus.resolve_request(&cx.tree(), id) {
                        self.set_focus(cx, Some(target), modality, false);
                    }
                } else if self.focus.focused_thing() == Some(id) {
                    self.set_focus(cx, None, modality, false);
                }
            }
        }
        for pending in std::mem::take(&mut self.focus_requests) {
            let request = pending.request;
            if request.clears() {
                self.set_focus(cx, None, modality, false);
            } else {
                let target = cx
                    .program
                    .resolve_focus(&cx.pipeline.geometry(), &request)
                    .and_then(|id| self.focus.resolve_request(&cx.tree(), id));
                if let Some(target) = target {
                    self.set_focus(cx, Some(target), modality, false);
                    match pending.activation {
                        Some(FocusActivation::Input { id, window }) if window == self.window_revision => {
                            self.text_activations.insert(id, (target, self.focus_revision));
                        }
                        Some(FocusActivation::TouchPress(input)) => {
                            if let Some(press) = self.text_press.as_mut().filter(|press| press.input == input)
                            {
                                press.focus = Some((target, self.focus_revision));
                            } else if let Some(&(id, window)) = self.text_releases.get(&input)
                                && window == self.window_revision
                            {
                                self.text_activations.insert(id, (target, self.focus_revision));
                            }
                        }
                        _ => {}
                    }
                } else {
                    cx.program.focus_failed(&request);
                }
            }
        }
        if let Some(id) = self.focus.last_holder().filter(|&id| cx.pipeline.entry_of(id).is_some()) {
            self.focus_chain = cx.tree().chain(id).map(|id| (id, cx.tree().scope(id))).collect();
        } else {
            self.focus_chain.clear();
        }
        self.drain(cx);
    }

    /// A text input took focus and opens its editing model. The value and
    /// rows it got while unfocused reach the model before its session
    /// starts; the selection they moved is written with the one focus sets.
    fn open_model(&mut self, cx: &mut Cx<'_, '_>, input: ThingId, by_pointer: bool) {
        self.text_scroll = Point64::default();
        let value = value_leaf(cx, input);
        // Its `input.type` went in this task: it is no text input (I1).
        let Some(config) = config_of(cx, input) else { return };
        let selection = selection_of(cx, input);
        let mask = mask_of(cx, input);
        let model = self.texts.entry(input).or_insert_with(|| TextInput::new(&value, config));
        model.set_mask(mask.as_deref());
        let mut outcome = catch_up(model, &value, config, selection, cx.t);
        let gained = model.focus_gained(cx.t, by_pointer);
        outcome.selection_changed |= gained.selection_changed;
        outcome.selection_changed |= sync_selection(model, selection);
        // A focus move that shows the input shows its caret too (I9, 06
        // §7.8); a press puts the caret at the pointer instead.
        if !by_pointer {
            self.reveal_caret(cx, input);
        }
        self.apply(cx, input, outcome, false);
    }

    fn window_within(&self, pipeline: &Pipeline) -> Vec<ThingId> {
        let local = self.window.focused().map(FocusTarget::thing);
        let portal = self.window.descendant().map(|owner| owner.thing);
        local.or(portal).map(|thing| Tree::new(pipeline).chain(thing).collect()).unwrap_or_default()
    }

    pub(super) fn commit_window_departure(&mut self, cx: &mut Cx<'_, '_>) {
        if let Some(editing) = self.editing_thing(cx) {
            self.commit_leave(cx, editing);
            self.committed = Some(editing);
        }
    }

    pub(super) fn commit_window_task(&mut self, cx: &mut Cx<'_, '_>, kind: TaskKind) {
        cx.modality(Modality::Pointer);
        self.focus_modality = TaskModality::Pointer;
        cx.begin(kind);
        self.commit_window_departure(cx);
        self.end_task(cx);
        self.follow_ups(cx);
    }

    pub(super) fn window_projection_needed(&self, pipeline: &Pipeline) -> bool {
        self.focus.focused() != self.window.focused()
            || self.written.focus_within != self.window_within(pipeline)
    }

    /// Project an already decided window focus into this native scope. An
    /// inactive scope's clear cannot replace the actual window owner.
    pub(super) fn project_window_focus(&mut self, cx: &mut Cx<'_, '_>) {
        let target = self.window.focused();
        if self.focus.focused() != target {
            self.set_focus_target(cx, target, self.focus_modality, false);
        } else {
            self.write_focus(cx);
        }
        self.drain(cx);
        self.sync_editing(cx);
    }

    pub(super) fn project_window_task(&mut self, cx: &mut Cx<'_, '_>, cause: super::window_focus::Cause) {
        self.focus_modality = cause.modality;
        if let Some(kind) = cause.kind {
            cx.begin(kind);
        }
        self.project_window_focus(cx);
        if cause.kind.is_some() {
            self.end_task(cx);
            self.follow_ups(cx);
        }
    }

    /// `focused`, `focus-within`, `focus-visible` and `content.text.editing`.
    fn write_focus(&mut self, cx: &mut Cx<'_, '_>) {
        let focused = self.focused(cx);
        let focused_run = self.focused_run(cx.pipeline);
        if self.written.focused_run != focused_run {
            if let Some((thing, _)) = self.written.focused_run {
                cx.readout(thing, "content.text.focused-run", Value::None);
            }
            if let Some((thing, index)) = focused_run {
                cx.readout(thing, "content.text.focused-run", number(index as f64));
            }
            self.written.focused_run = focused_run;
        }
        if self.written.focused != focused {
            if let Some(old) = self.written.focused {
                cx.bind(old, leaf!("interaction.focus.focused"), Value::Boolean(false));
            }
            if let Some(new) = focused {
                cx.bind(new, leaf!("interaction.focus.focused"), Value::Boolean(true));
            }
            self.written.focused = focused;
        }
        let within = self.window_within(cx.pipeline);
        if let Some(target) = self.window.focus_target() {
            for &scope in &within {
                if cx.tree().scope(scope).is_some() {
                    if target.scope.as_ref() == self.window.scope() {
                        self.foreign_focus_members.remove(&scope);
                    } else {
                        self.foreign_focus_members.insert(scope, target.clone());
                    }
                }
            }
        }
        let old = std::mem::replace(&mut self.written.focus_within, within.clone());
        write_set(cx, "interaction.focus.focus-within", &old, &within);
        let editable = focused.is_some_and(|f| {
            cx.pipeline.entry_of(f).and_then(|e| e.facts.input.as_ref()).is_some_and(|i| i.editable)
        });
        let visible = focused.filter(|_| self.focus.focus_visible(editable));
        if self.written.focus_visible != visible {
            if let Some(old) = self.written.focus_visible {
                cx.readout(old, "interaction.focus.focus-visible", Value::Boolean(false));
            }
            if let Some(new) = visible {
                cx.readout(new, "interaction.focus.focus-visible", Value::Boolean(true));
            }
            self.written.focus_visible = visible;
        }
        let editing = self.editing_thing(cx);
        if self.written.editing != editing {
            if let Some(old) = self.written.editing {
                cx.readout(old, "content.text.editing", Value::Boolean(false));
            }
            if let Some(new) = editing {
                cx.readout(new, "content.text.editing", Value::Boolean(true));
            }
            self.written.editing = editing;
        }
    }

    // --- the focused input ------------------------------------------------

    /// Runs `f` on the input's model with its laid-out display text. The
    /// paragraph is the last layout's; when edits since then changed the
    /// display text, it is shaped again with the same style and box.
    fn with_layout<R>(
        &mut self,
        cx: &mut Cx<'_, '_>,
        input: ThingId,
        f: impl FnOnce(&mut TextInput, &InputGeometry<'_>, f64) -> R,
    ) -> Option<R> {
        let mask = mask_of(cx, input);
        let entry = cx.pipeline.entry_of(input)?;
        let laid = cx.pipeline.layout.node(entry.node)?;
        let content = laid.content_box;
        let caret_width = entry.facts.input.as_ref().map_or(2.0, |i| i.caret_width);
        let measurer = cx.pipeline.measurer.as_ref()?;
        let current = measurer.paragraph(entry.node)?;
        let model = self.texts.get_mut(&input)?;
        model.set_mask(mask.as_deref());
        let mut display = String::new();
        model.display(&mut display);
        let secure = !display.is_empty() && entry.facts.input.as_ref().is_some_and(|input| input.secure);
        let fresh;
        let paragraph = if current.text() == display && current.style().secure == secure {
            current
        } else {
            let style = crate::text::paragraph::TextStyle { secure, ..*current.style() };
            let mut p =
                Paragraph::new_spans(measurer.fonts(), &display, &style, current.kind(), current.spans());
            p.layout(TextBox::new(Some(content.width), Some(content.height)));
            fresh = p;
            &fresh
        };
        let origin = Point64::new(content.x, content.y);
        let geometry = InputGeometry::new(paragraph, origin, self.text_scroll, caret_width);
        let result = f(model, &geometry, cx.t);
        let caret = model.display_caret();
        self.text_scroll = geometry.reveal(caret);
        Some(result)
    }

    /// Scrolls the focused input's text the least that shows its caret
    /// (I9) after a change that did not run under [`Self::with_layout`].
    fn reveal_caret(&mut self, cx: &mut Cx<'_, '_>, input: ThingId) {
        self.with_layout(cx, input, |_, _, _| {});
    }

    /// Applies an edit's outcome: the value and selection writes (bind
    /// leaves, I3), the readouts, a commit and a clipboard write. A changed
    /// value closes the edit menu shown for the input.
    fn apply(&mut self, cx: &mut Cx<'_, '_>, input: ThingId, outcome: EditOutcome, typing: bool) {
        if outcome.consumed || outcome.value_changed || outcome.selection_changed {
            cx.out.builtins = true;
            cx.out.consumed |= outcome.consumed;
        }
        let Some(model) = self.texts.get(&input) else { return };
        if outcome.selection_changed && !outcome.value_changed {
            cx.program.history_input(HistoryInput::Boundary);
        }
        if outcome.value_changed && typing {
            cx.program.history_input(HistoryInput::Typing { thing: input });
        }
        if outcome.value_changed {
            // The menu's commands and token were for the value before; a
            // selection change alone keeps them (09 §5.10 item 4).
            if self.menu.is_some_and(|m| m.target == input) {
                self.menu = None;
                self.focused_at_menu = None;
                cx.out.requests.push(Request::EditMenuClose);
            }
            let value = text(model.value());
            let previous = cx.leaf(input, leaf!("input.value"));
            cx.bind(input, leaf!("input.value"), value);
            // One-way source expressions and rejected writes do not change the
            // effective value. Only an accepted user change touches the input.
            if cx.leaf(input, leaf!("input.value")) != previous {
                cx.readout(input, "input.validation.touched", Value::Boolean(true));
            }
        }
        if outcome.selection_changed {
            let TextRange { start, end } = model.selection_graphemes(&UNICODE);
            let caret = model.caret_position(&UNICODE);
            cx.bind(
                input,
                leaf!("input.selection"),
                record(&[("start", number(f64::from(start))), ("end", number(f64::from(end)))]),
            );
            cx.readout(input, "input.caret.position", number(f64::from(caret)));
        }
        if outcome.value_changed && self.focus.focused_thing() == Some(input) {
            // The edit changed the paragraph the earlier layout query used (I9).
            self.reveal_caret(cx, input);
        }
        if let Some(copy) = outcome.copy {
            cx.out.requests.push(Request::ClipboardWrite { text: copy });
        }
        if let Some(commit) = outcome.commit {
            queue_commit(cx, input, &commit, false);
        }
    }

    /// At the end of a task: an input value that changed outside the
    /// input's own edits reaches the model (I6), and so do its rows as they
    /// read now. A session they end commits in this task (06 §9.3 item 3).
    fn sync_editing(&mut self, cx: &mut Cx<'_, '_>) {
        if let Some(focused) = self.focus.focused_thing()
            && cx.pipeline.entry_of(focused).is_none()
        {
            // An unmounted input dispatches nothing (I4).
            cx.program.history_input(HistoryInput::Boundary);
            self.focus.forget(focused);
            self.focus_revision = self.focus_revision.wrapping_add(1);
        }
        let focused = self.focused(cx).filter(|&f| self.is_text_input(cx, f));
        self.sync_resting(cx, focused);
        let Some(thing) = focused else {
            self.write_focus(cx);
            return;
        };
        let value = value_leaf(cx, thing);
        // Its `input.type` went in this task: it is no text input (I1).
        let Some(config) = config_of(cx, thing) else {
            self.write_focus(cx);
            return;
        };
        let selection = selection_of(cx, thing);
        let mask = mask_of(cx, thing);
        let Some(model) = self.texts.get_mut(&thing) else { return };
        model.set_mask(mask.as_deref());
        let mut outcome = catch_up(model, &value, config, selection, cx.t);
        let commit = outcome.commit.take();
        if outcome.selection_changed {
            self.reveal_caret(cx, thing);
        }
        self.apply(cx, thing, outcome, false);
        if let Some(commit) = commit {
            self.focus_revision = self.focus_revision.wrapping_add(1);
            // The session stopped editing in this task: its commit runs
            // before the task ends (06 §9.3 items 3 and 5).
            queue_commit(cx, thing, &commit, true);
            self.drain(cx);
        }
        self.write_focus(cx);
    }

    /// I6 for the inputs that keep an editing model without focus: a value
    /// written from outside since the last sync clears their undo and redo
    /// and puts their selection at its end now, so every such write counts,
    /// not only the one a later focus finds.
    fn sync_resting(&mut self, cx: &mut Cx<'_, '_>, focused: Option<ThingId>) {
        let resting: Vec<ThingId> = self.texts.keys().copied().filter(|&t| Some(t) != focused).collect();
        for thing in resting {
            if !self.is_text_input(cx, thing) {
                continue;
            }
            let value = match cx.leaf(thing, leaf!("input.value")) {
                Value::Text(v) => v,
                _ => Rc::from(""),
            };
            let selection = selection_of(cx, thing);
            let Some(model) = self.texts.get_mut(&thing) else { continue };
            let mut outcome = model.set_value_external(&value, selection.is_some(), cx.t, &UNICODE);
            outcome.selection_changed |= sync_selection(model, selection);
            outcome.value_changed = false;
            if outcome.selection_changed {
                self.apply(cx, thing, outcome, false);
            }
        }
    }

    /// The center of a thing's bounds, for synthesized events (P1).
    fn center_of(&self, cx: &Cx<'_, '_>, thing: ThingId) -> PayloadCall {
        let b = cx.tree().bounds_of(thing).unwrap_or_default();
        PayloadCall::Point { x: f64::from(b.x + b.width / 2.0), y: f64::from(b.y + b.height / 2.0) }
    }

    /// Forgets the models of unmounted inputs.
    pub fn forget_unmounted(&mut self, pipeline: &Pipeline, program: &dyn Program) {
        self.foreign_focus_members
            .retain(|&scope, _| program.mounted(scope).unwrap_or_else(|| pipeline.entry_of(scope).is_some()));
        self.texts
            .retain(|&thing, _| program.mounted(thing).unwrap_or_else(|| pipeline.entry_of(thing).is_some()));
        if let Some(armed) = self.space_armed
            && pipeline.entry_of(armed).is_none()
        {
            self.space_armed = None;
        }
    }

    /// The layout task's input part (07 §7.3 item 3) on the geometry just
    /// painted: when the thing under a resting pointer changed or the
    /// focused thing can no longer hold focus, hover, `pressed` and focus
    /// follow in a layout task. Returns whether one ran.
    pub fn after_paint(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        let native_custody = self
            .pressed_drag
            .as_ref()
            .and_then(|press| press.native.as_ref())
            .is_some_and(|native| native.custody);
        self.retire_pressed_drag(cx);
        let native_lost = native_custody && self.pressed_drag.is_none();
        let hit = self.position.and_then(|p| {
            resizing::hit(cx.pipeline, layout::Point::new(f64::from(p.x), f64::from(p.y)), cx.env.density).0
        });
        let lost = self.focus.focused_thing().filter(|_| !self.focus_valid(cx));
        let handle_lost = self.pointer.active_claim().is_some_and(|claim| {
            claim.kind == ClaimKind::TextSelection
                && self.window_text_claim() != Some(claim.thing)
                && (self.focus.focused_thing() != Some(claim.thing)
                    || self.texts.get(&claim.thing).is_none_or(|m| !m.config().editable))
        });
        let capture_lost = native_lost
            || handle_lost
            || self.pointer.capture_target().is_some_and(|t| !cx.tree().can_receive(t));
        let move_lost = self.moving.as_ref().is_some_and(|m| !cx.tree().can_receive(m.thing));
        let rotate_lost = self.rotating.as_ref().is_some_and(|r| !cx.tree().can_receive(r.thing))
            || self.rotation_target.is_some_and(|t| !cx.tree().can_receive(t));
        let resize_lost = self.resizing.as_ref().is_some_and(|r| !cx.tree().can_receive(r.thing));
        let drag_changed = self.internal_drag_changed(cx) || self.external_drop_changed(cx);
        let text_changed = self.window_text_needs_reconcile(cx);
        if hit == self.hit
            && lost.is_none()
            && !capture_lost
            && !move_lost
            && !rotate_lost
            && !resize_lost
            && !drag_changed
            && !text_changed
            && !self.scroll_move
        {
            return false;
        }
        cx.begin(TaskKind::Layout);
        if text_changed {
            self.reconcile_window_text(cx);
        }
        if capture_lost {
            self.text_handle_drag = None;
            cx.program.history_input(HistoryInput::PointerCancelAll);
            let mut steps = Vec::new();
            self.pointer.cancel(CancelCause::CaptureLost, &cx.tree(), &mut steps);
            self.run_steps(cx, &mut steps, false);
        }
        if move_lost {
            self.end_move(cx, true);
        }
        if rotate_lost {
            if self.rotation_target.is_some() {
                cx.program.history_input(HistoryInput::Gesture {
                    kind: GestureKind::Rotate,
                    phase: GesturePhase::Cancel,
                });
            }
            self.end_rotate(cx, true);
            self.rotation_target = None;
            self.rotation_value = None;
        }
        if resize_lost {
            self.end_resize(cx, true);
        }
        if drag_changed {
            self.reconcile_internal_drag(cx);
            self.reconcile_external_drop(cx);
        }
        if std::mem::take(&mut self.scroll_move)
            && let Some(pointer) = self.pointer_input.clone()
        {
            let mut steps = Vec::new();
            let input = PointerInput { kind: PointerPhase::Move, ..pointer };
            self.pointer.moved(&input, hit, &cx.tree(), self.window.is_held("Space"), &mut steps);
            self.run_steps(cx, &mut steps, false);
        }
        if let Some(lost) = lost {
            self.focus_revision = self.focus_revision.wrapping_add(1);
            cx.program.history_input(HistoryInput::Boundary);
            // 06 §7.5 item 3: the nearest focusable ancestor, or nothing. A
            // mounted input that stopped editing takes its composition into
            // the value, writes it and commits (I4, 06 §9.3 item 7); the
            // commit's keys run even when it became disabled or invisible.
            let mounted = cx.pipeline.entry_of(lost).is_some();
            let next = if mounted {
                let tree = cx.tree();
                tree.chain(lost).skip(1).find(|&t| tree.focusable(t))
            } else {
                None
            };
            if mounted && let Some(commit) = self.leave_session(cx, lost) {
                queue_commit(cx, lost, &commit, true);
            }
            if !mounted {
                self.focus.forget(lost);
            }
            {
                let tree = cx.tree();
                self.focus.set(&tree, None, TaskModality::Pointer);
                self.window.set(
                    None,
                    super::window_focus::Cause {
                        time: cx.t,
                        kind: cx.out.kind,
                        modality: TaskModality::Pointer,
                    },
                );
            }
            if let Some(next) = next {
                self.set_focus(cx, Some(next), TaskModality::Pointer, false);
            }
            self.write_focus(cx);
        }
        self.update_hover(cx, hit);
        self.update_capture(cx, hit);
        self.end_task(cx);
        true
    }

    /// The window lost system focus (06 §5.11 item 2): a running press is
    /// cancelled, held keys and modifiers clear without releases, wheel
    /// sequences end and Space activation disarms. Focus stays.
    pub fn window_blur(&mut self, cx: &mut Cx<'_, '_>) {
        self.discard_pressed_drag(cx);
        self.selection.pending = None;
        self.selected_text_press = None;
        self.text_press = None;
        self.text_handle_drag = None;
        self.window_revision = self.window_revision.wrapping_add(1);
        self.focus_revision = self.focus_revision.wrapping_add(1);
        cx.begin(TaskKind::FollowUp { activation: false });
        cx.program.history_input(HistoryInput::PointerCancelAll);
        let mut steps = Vec::new();
        {
            let tree = cx.tree();
            self.pointer.cancel(CancelCause::WindowBlur, &tree, &mut steps);
        }
        self.run_steps(cx, &mut steps, false);
        self.end_move(cx, true);
        self.cancel_drop(cx);
        self.bar_drag = None;
        self.window.window_blur();
        self.wheel.end();
        for (&thing, hold) in &cx.pipeline.scroll {
            if hold.overscroll != layout::Point::new(0.0, 0.0) {
                cx.out.overscrolls.push(super::pipeline::Overscrolled {
                    thing,
                    displacement: hold.overscroll,
                    release: Some(cx.t),
                });
            }
        }
        self.scroll_motion = Default::default();
        self.pinch.end();
        self.end_rotate(cx, true);
        self.rotation_target = None;
        self.rotation_value = None;
        self.touch_pinch = None;
        self.touch_rotation = None;
        self.touches.clear();
        self.space_armed = None;
        self.update_capture(cx, self.hit);
        self.end_task(cx);
        self.follow_ups(cx);
    }

    /// The pointer's position and its last movement, in viewport px.
    pub fn pointer_state(&self) -> (Option<Point>, Point) {
        (self.position, self.delta)
    }

    /// The built-in of `context` on a text input: the platform's edit menu
    /// with the commands the input can run now (schema/03 P7, 09 §5.10).
    fn edit_menu(&mut self, cx: &mut Cx<'_, '_>, target: ThingId, position: Point, kind: EditMenuKind) {
        if self.window_text_edit_menu(cx, target, position, kind) {
            return;
        }
        // The current rows, also when a handler of this task changed them (I1).
        let Some(facts) = config_of(cx, target) else { return };
        if !facts.editable {
            return;
        }
        let model = self.texts.get(&target);
        let selected = model.is_some_and(|m| {
            let (start, end) = m.selection_range();
            start != end && m.config().editable
        });
        let focused = self.focus.focused_thing() == Some(target);
        let mut commands = Vec::new();
        if selected && focused && !facts.secure && !facts.readonly {
            commands.push(EditCommand::Cut);
        }
        if selected && focused && !facts.secure {
            commands.push(EditCommand::Copy);
        }
        if !facts.readonly {
            commands.push(EditCommand::Paste);
        }
        commands.push(EditCommand::SelectAll);
        let anchor = if focused { self.caret_rect(cx.pipeline, target) } else { None };
        let anchor = anchor.or_else(|| cx.tree().bounds_of(target)).unwrap_or_default();
        self.menu_token += 1;
        let token = self.menu_token;
        cx.out.requests.push(Request::EditMenu { kind, position, anchor, commands, token });
        self.menu = Some(ShownMenu {
            target,
            token,
            kind,
            position,
            focus_revision: self.focus_revision,
            window_selection: false,
            selection_lease: None,
        });
    }

    /// The edit menu closes when its input unmounts or loses focus (09
    /// §5.10).
    pub fn close_menu(&mut self, pipeline: &Pipeline, out: &mut Vec<Request>) {
        let Some(target) = self.menu.map(|m| m.target) else { return };
        let gone = pipeline.entry_of(target).is_none()
            || self.menu.is_some_and(|menu| {
                menu.window_selection
                    && (!self.window_text_menu_owner(&menu)
                        || !pipeline.entry_of(menu.target).is_some_and(|entry| {
                            entry.facts.shown && entry.facts.selectable && entry.facts.input.is_none()
                        }))
            });
        let unfocused = self.focus.focused_thing() != Some(target) && self.focused_at_menu == Some(target);
        if gone || unfocused {
            out.push(Request::EditMenuClose);
            self.menu = None;
        }
        let shown = self.menu.map(|m| m.target);
        self.focused_at_menu = self.focus.focused_thing().filter(|&f| Some(f) == shown);
    }

    /// The core gesture timer of text drag-selection (06 §5.6 Autoscroll,
    /// 07 §3.5): while the pointer rests within AUTOSCROLL of the input's
    /// content box edge or beyond it, each frame scrolls the input's text
    /// by 1.2 px/ms × (32 − d) ÷ 32 (d in screen px, 0 beyond the edge) and
    /// dispatches a synthetic `move`. Returns whether it ran, so the frame
    /// asks for the next vsync.
    pub fn autoscroll(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        if self.internal_drag.is_some() || self.external_drop.active || self.window_text_claim().is_some() {
            return self.drag_autoscroll(cx);
        }
        if self.pointer.active_claim().is_some_and(|c| matches!(c.kind, ClaimKind::Move | ClaimKind::Resize))
        {
            return self.move_autoscroll(cx);
        }
        let claim = self
            .pointer
            .active_claim()
            .filter(|c| c.kind == ClaimKind::TextSelection && self.focus.focused_thing() == Some(c.thing));
        let position = self.text_handle_drag.as_ref().map_or(self.position, |h| {
            Some(Point { x: h.pointer.position.x - h.offset.x, y: h.pointer.position.y - h.offset.y })
        });
        let pointer =
            self.text_handle_drag.as_ref().map(|h| h.pointer.clone()).or_else(|| self.pointer_input.clone());
        let (Some(claim), Some(position), Some(pointer)) = (claim, position, pointer) else {
            self.autoscroll_at = None;
            return false;
        };
        let input = claim.thing;
        let (Some(local), Some(b)) = (cx.tree().to_local(input, position), content_box(cx, input)) else {
            return false;
        };
        let multiline = cx
            .pipeline
            .entry_of(input)
            .and_then(|e| e.facts.input.as_ref())
            .is_some_and(|i| i.kind == crate::interaction::text_edit::InputKind::Multiline);
        let density = if cx.env.density.is_finite() && cx.env.density > 0.0 { cx.env.density } else { 1.0 };
        let (at, start, end) = if multiline {
            (f64::from(local.y), b.y, b.y + b.height)
        } else {
            (f64::from(local.x), b.x, b.x + b.width)
        };
        // Distance to the nearer edge in screen px, 0 at or beyond it.
        let (direction, d) = if at < start + AUTOSCROLL_ZONE / density {
            (-1.0, ((at - start) * density).clamp(0.0, AUTOSCROLL_ZONE))
        } else if at > end - AUTOSCROLL_ZONE / density {
            (1.0, ((end - at) * density).clamp(0.0, AUTOSCROLL_ZONE))
        } else {
            self.autoscroll_at = None;
            return false;
        };
        let since = self.autoscroll_at.map_or(0.0, |last| (cx.t - last).max(0.0));
        self.autoscroll_at = Some(cx.t);
        let step = direction * AUTOSCROLL_SPEED * (AUTOSCROLL_ZONE - d) / AUTOSCROLL_ZONE * since;
        if multiline {
            self.text_scroll.y += step;
        } else {
            self.text_scroll.x += step;
        }
        cx.begin(TaskKind::Input { activation: false });
        let mut steps = Vec::new();
        {
            let tree = cx.tree();
            let space = self.window.is_held("Space");
            let synthetic = PointerInput { kind: PointerPhase::Move, ..pointer };
            self.pointer.moved(&synthetic, self.hit, &tree, space, &mut steps);
        }
        self.run_steps(cx, &mut steps, false);
        self.end_task(cx);
        true
    }

    /// A stationary contact matures on the core clock, without a shell timer.
    pub fn advance_long_press(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        if self.pointer.long_press_due().is_none_or(|due| due > cx.t) {
            return false;
        }
        let mut steps = Vec::new();
        self.pointer.advance_long_press(cx.t, &cx.tree(), &mut steps);
        let changed = !steps.is_empty();
        if changed {
            cx.modality(Modality::Touch);
            self.run_steps(cx, &mut steps, false);
            self.follow_ups(cx);
        }
        changed
    }

    pub fn long_press_due(&self) -> Option<f64> {
        self.pointer.long_press_due()
    }

    pub fn long_press_timer(&self) -> Option<(u64, f64)> {
        let press = self.text_press.as_ref()?;
        (self.pointer.sequence_pointer() == Some(press.pointer))
            .then(|| self.pointer.long_press_due().map(|due| (press.input, due)))
            .flatten()
    }

    fn move_autoscroll(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        let (Some(thing), Some(pointer)) = (self.manipulating_thing(), self.position) else {
            self.autoscroll_at = None;
            return false;
        };
        let density = if cx.env.density > 0.0 && cx.env.density.is_finite() { cx.env.density } else { 1.0 };
        let speed = |at: f64, start: f64, end: f64| {
            let (direction, distance) = if at < start + AUTOSCROLL_ZONE / density {
                (-1.0, ((at - start) * density).clamp(0.0, AUTOSCROLL_ZONE))
            } else if at > end - AUTOSCROLL_ZONE / density {
                (1.0, ((end - at) * density).clamp(0.0, AUTOSCROLL_ZONE))
            } else {
                return 0.0;
            };
            direction * AUTOSCROLL_SPEED * (AUTOSCROLL_ZONE - distance) / AUTOSCROLL_ZONE
        };
        let tree = cx.tree();
        let candidate = tree.chain(thing).skip(1).find_map(|thing| {
            let mut scroller = tree.scroller(thing)?;
            if let Some((offset, zoom)) = cx.pipeline.effective_scroll(thing) {
                scroller.offset = offset;
                scroller.zoom = zoom;
            }
            let b = scroller.viewport;
            let velocity = layout::Point::new(
                if scroller.axis.horizontal() { speed(f64::from(pointer.x), b.x, b.right()) } else { 0.0 },
                if scroller.axis.vertical() { speed(f64::from(pointer.y), b.y, b.bottom()) } else { 0.0 },
            );
            scroller.can_move(velocity).then_some((thing, scroller, velocity))
        });
        let Some((thing, scroller, velocity)) = candidate else {
            self.autoscroll_at = None;
            return false;
        };
        let since = self.autoscroll_at.map_or(0.0, |last| (cx.t - last).max(0.0));
        self.autoscroll_at = Some(cx.t);
        let offset = scroller.scrolled_by(layout::Point::new(velocity.x * since, velocity.y * since));
        if offset != scroller.offset {
            cx.begin(TaskKind::Input { activation: false });
            self.scroll_to(cx, thing, offset, None);
            self.scroll_move = true;
            self.end_task(cx);
        }
        true
    }

    /// The thing the last focus move went to, which the next layout shows
    /// (06 §7.8).
    pub fn take_reveal(&mut self) -> Option<FocusTarget<ThingId>> {
        self.reveal.take()
    }

    /// The capture target of the pointer (schema/03 `captured`).
    pub fn capture_target(&self) -> Option<ThingId> {
        self.pointer.capture_target()
    }

    /// The direct manipulation whose camera remains stable while its design writes.
    pub fn manipulating_thing(&self) -> Option<ThingId> {
        self.moving
            .as_ref()
            .map(|m| m.thing)
            .or_else(|| self.resizing.as_ref().map(|r| r.thing))
            .or_else(|| self.internal_drag.as_ref().map(|drag| drag.projection.item))
    }

    /// The running claimed gesture's kind (P3 item 1).
    pub fn claim(&self) -> Option<ClaimKind> {
        self.pointer.active_claim().map(|c| c.kind)
    }

    // --- output -----------------------------------------------------------

    /// The focused input's editing state for layout and paint.
    pub fn editing(&self, pipeline: &Pipeline, t: f64, caret_blink: Option<f64>) -> Option<Editing> {
        let thing = self.focus.focused_thing()?;
        pipeline.entry_of(thing)?.facts.input.as_ref()?;
        let model = self.texts.get(&thing)?;
        let mut display = String::new();
        let preedit = model.display(&mut display);
        let (start, end) = model.selection_range();
        let selection = if preedit.is_some() { (0, 0) } else { (start, end) };
        Some(Editing {
            thing,
            display,
            selection,
            caret: model.display_caret(),
            caret_lit: model.config().editable && model.caret_visible(t, caret_blink),
            preedit,
            scroll: self.text_scroll,
            touch_handles: self.touch_handles == Some(thing) && model.config().editable && preedit.is_none(),
            selection_handle_drag: preedit.is_none()
                && self.text_handle_drag.as_ref().is_some_and(|h| h.thing == thing && h.anchor.is_some())
                && self
                    .pointer
                    .active_claim()
                    .is_some_and(|c| c.thing == thing && c.kind == ClaimKind::TextSelection),
        })
    }

    /// When the caret next blinks, for the schedule (07 §2.3 item 3).
    pub fn caret_due(&self, t: f64, caret_blink: Option<f64>) -> Option<f64> {
        let thing = self.focus.focused_thing()?;
        self.texts.get(&thing)?.caret_next_toggle(t, caret_blink)
    }

    pub(super) fn queue_focus(
        &mut self,
        requests: Vec<crate::runtime::FocusRequest>,
        activation: Option<FocusActivation>,
    ) {
        self.focus_requests.extend(requests.into_iter().map(|request| PendingFocus { request, activation }));
    }

    pub(super) fn record_text_input(&mut self, id: u64, target: ThingId, revision: u64) {
        self.text_activations.insert(id, (target, revision));
    }

    pub(super) fn settle_text_inputs(
        &mut self,
        pipeline: &Pipeline,
        program: &dyn Program,
        results: &mut [InputResult],
    ) {
        self.text_releases.clear();
        if self.text_activations.is_empty() {
            return;
        }
        for result in results {
            if let Some(&(target, revision)) = self.text_activations.get(&result.id) {
                result.text_input = self.confirms_text_input(pipeline, program, target, revision);
            }
        }
        self.text_activations.clear();
    }

    /// A real text activation still owns the frame's editable session.
    pub(super) fn confirms_text_input(
        &self,
        pipeline: &Pipeline,
        program: &dyn Program,
        target: ThingId,
        revision: u64,
    ) -> bool {
        self.focus_revision == revision
            && self.focus_requests.is_empty()
            && self.focus.focused() == Some(FocusTarget::Thing(target))
            && Tree::new(pipeline).focusable(target)
            && program.mounted(target) != Some(false)
            && program.navigation_target(Some(target)) == Some(target)
            && pipeline
                .entry_of(target)
                .and_then(|entry| entry.facts.input.as_ref())
                .is_some_and(|input| input.editable && !input.readonly && input.manipulation_editable)
            && self
                .texts
                .get(&target)
                .is_some_and(|model| model.config().editable && !model.config().readonly)
    }

    /// The text-input session requests when the focused input's session
    /// opened, changed or closed (09 §6.1).
    pub fn session_requests(&mut self, pipeline: &Pipeline, program: &dyn Program) {
        let focused =
            self.window.focused().map(FocusTarget::thing).filter(|&f| pipeline.entry_of(f).is_some());
        let current = focused.and_then(|thing| {
            let entry = pipeline.entry_of(thing)?;
            let facts = entry.facts.input.as_ref()?;
            let (keyboard_type, autocomplete) = (facts.keyboard_type.clone(), facts.autocomplete.clone());
            let caret = self.caret_rect(pipeline, thing)?;
            let model = self.texts.get_mut(&thing)?;
            let fields =
                SessionFields { keyboard_type: &keyboard_type, autocomplete: autocomplete.as_deref() };
            let mut session = model.session(TextInputPhase::Update, caret, fields);
            session.target = program.identity(thing).map(|id| id.to_string());
            Some((thing, session))
        });
        self.window.offer_session(current);
    }

    /// The caret box of the focused input in logical window px.
    fn caret_rect(&self, pipeline: &Pipeline, thing: ThingId) -> Option<desen_frame::Rect> {
        let entry = pipeline.entry_of(thing)?;
        let laid = pipeline.layout.node(entry.node)?;
        let content = laid.content_box;
        let paragraph = pipeline.measurer.as_ref()?.paragraph(entry.node)?;
        let caret_width = entry.facts.input.as_ref().map_or(2.0, |i| i.caret_width);
        let model = self.texts.get(&thing)?;
        let geometry =
            InputGeometry::new(paragraph, Point64::new(content.x, content.y), self.text_scroll, caret_width);
        let local = geometry.caret_rect(model.display_caret().min(paragraph.text().len()));
        let rect = pipeline
            .geometry()
            .painted_rect(
                thing,
                layout::Rect::new(
                    f64::from(local.x),
                    f64::from(local.y),
                    f64::from(local.width),
                    f64::from(local.height),
                ),
                Space::Local,
                Space::Viewport,
            )
            .ok()?;
        let rect =
            desen_frame::Rect::new(rect.x as f32, rect.y as f32, rect.width as f32, rect.height as f32);
        (rect.x.is_finite() && rect.y.is_finite() && rect.width.is_finite() && rect.height.is_finite())
            .then_some(rect)
    }
}

/// `input.commit` with `{ value, cause, changed }` (06 §9.3, I4).
fn commit_event(commit: &Commit) -> (Event, Payload) {
    let cause = match commit.cause {
        CommitCause::Enter => "enter",
        CommitCause::Leave => "leave",
    };
    let payload = Payload::default()
        .field("value", text(&commit.value))
        .field("cause", sym(cause))
        .field("changed", Value::Boolean(commit.changed));
    (Event::new("input.commit"), payload)
}

/// Queues `input.commit` at the input (06 §9.3 items 2–3): Enter's after
/// the key's built-ins, a leave commit in the transaction that ended the
/// session. `ended`: the session ended because the input became disabled
/// or invisible, and its keys still run (§4.11 item 7, §9.3 item 5).
fn queue_commit(cx: &mut Cx<'_, '_>, input: ThingId, commit: &Commit, ended: bool) {
    cx.readout(input, "input.validation.touched", Value::Boolean(true));
    let (event, payload) = commit_event(commit);
    cx.enqueue(input, &event, &payload, ended);
}

/// The event of a clipboard command (M4).
fn clipboard_path(command: ClipboardCommand) -> &'static str {
    match command {
        ClipboardCommand::Copy => "manipulation.clipboard.copy",
        ClipboardCommand::Cut => "manipulation.clipboard.cut",
        ClipboardCommand::Paste => "manipulation.clipboard.paste",
    }
}

/// Writes a boolean readout false where it left and true where it came.
fn write_set(cx: &mut Cx<'_, '_>, path: &str, old: &[ThingId], new: &[ThingId]) {
    for &thing in old.iter().filter(|t| !new.contains(t)) {
        cx.readout(thing, path, Value::Boolean(false));
    }
    for &thing in new.iter().filter(|t| !old.contains(t)) {
        cx.readout(thing, path, Value::Boolean(true));
    }
}

/// The scrollbar hit strip under `point` (06 §4.12 item 2): a scroller's
/// bars are tested above its children, so the innermost scroller around
/// the hit thing whose strip holds the point wins.
fn scrollbar_at(cx: &Cx<'_, '_>, hit: Option<ThingId>, point: Point) -> Option<BarHit> {
    let tree = cx.tree();
    let inside = |r: layout::Rect, p: layout::Point| {
        p.x >= r.x && p.x < r.x + r.width && p.y >= r.y && p.y < r.y + r.height
    };
    let point = layout::Point::new(f64::from(point.x), f64::from(point.y));
    for thing in tree.chain(hit?) {
        let Some(facts) = cx.pipeline.entry_of(thing).and_then(|e| e.facts.scroll) else { continue };
        if !facts.bars {
            continue;
        }
        let (Some(scroller), Some(local)) = (tree.scroller(thing), tree.local_point(thing, point)) else {
            continue;
        };
        let bars = scrollbars(&scroller, facts.thickness);
        for (vertical, bar) in [(true, bars.vertical), (false, bars.horizontal)] {
            if let Some(bar) = bar
                && inside(bar.hit, local)
            {
                let along = if vertical { local.y } else { local.x };
                let (start, len) =
                    if vertical { (bar.thumb.y, bar.thumb.height) } else { (bar.thumb.x, bar.thumb.width) };
                let on_thumb = along >= start && along < start + len;
                return Some(BarHit { scroller: thing, vertical, on_thumb, along });
            }
        }
    }
    None
}

/// AUTOSCROLL (07 §17): the zone along an edge, in screen px, and the top
/// speed in px per ms.
const AUTOSCROLL_ZONE: f64 = 32.0;
const AUTOSCROLL_SPEED: f64 = 1.2;

/// A laid-out input's content box in its local px.
fn content_box(cx: &Cx<'_, '_>, input: ThingId) -> Option<layout::Rect> {
    let entry = cx.pipeline.entry_of(input)?;
    Some(cx.pipeline.layout.node(entry.node)?.content_box)
}

/// `scroll.scrollbar.thickness` of a scroller.
fn scroll_thickness(cx: &Cx<'_, '_>, scroller: ThingId) -> f64 {
    cx.pipeline.entry_of(scroller).and_then(|e| e.facts.scroll).map_or(6.0, |f| f.thickness)
}

/// The deepest painted thing hit at `point` (06 §4.12).
fn hit_at(pipeline: &Pipeline, point: Point) -> Option<ThingId> {
    pipeline.hit(layout::Point::new(f64::from(point.x), f64::from(point.y)))
}

/// The input's `input.value` leaf.
fn value_leaf(cx: &mut Cx<'_, '_>, thing: ThingId) -> Rc<str> {
    match cx.leaf(thing, leaf!("input.value")) {
        Value::Text(v) => v,
        _ => Rc::from(""),
    }
}

/// Brings an input's model up to `value`, its `input.value` leaf, and
/// `config`, its rows. A value written outside the input's own edits comes
/// first (I6): a running composition drops and the selection moves. Then
/// the rows: a session they end takes its composition into the value and
/// commits (06 §9.3 item 7). The outcome writes what the model changed;
/// the leaf's own value is not written back.
fn catch_up(
    model: &mut TextInput,
    value: &str,
    config: InputConfig,
    selection: Option<TextRange>,
    t: f64,
) -> EditOutcome {
    let external = model.set_value_external(value, selection.is_some(), t, &UNICODE);
    let selected = sync_selection(model, selection);
    let mut outcome = model.set_config(config, t, &UNICODE);
    outcome.selection_changed |= external.selection_changed || selected;
    outcome
}

/// Read the effective bind edge, including the user's held caret movements.
fn selection_of(cx: &mut Cx<'_, '_>, thing: ThingId) -> Option<TextRange> {
    if cx.bind_source(thing, leaf!("input.selection")) == BindSource::Uncontrolled {
        return None;
    }
    let Value::Record(fields) = cx.leaf(thing, leaf!("input.selection")) else { return None };
    let (Some(Value::Number(start)), Some(Value::Number(end))) = (fields.get("start"), fields.get("end"))
    else {
        return None;
    };
    (start.is_finite() && end.is_finite())
        .then_some(TextRange { start: start.max(0.0).floor() as u32, end: end.max(0.0).floor() as u32 })
}

fn sync_selection(model: &mut TextInput, selection: Option<TextRange>) -> bool {
    let Some(range) = selection else { return false };
    let count = u32::try_from(crate::unicode::grapheme_count(model.value())).unwrap_or(u32::MAX);
    let range = TextRange {
        start: range.start.min(range.end).min(count),
        end: range.start.max(range.end).min(count),
    };
    // An equal ordered range can have a backwards anchor: keep its moving end.
    range != model.selection_graphemes(&UNICODE)
        && model.set_selection_graphemes(&UNICODE, range).selection_changed
}

/// The model configuration from the input's rows (schema/03 I1–I9) as
/// they read now, not as the last layout read them: a row a handler wrote
/// counts in its own task, so a session it ends commits in the transaction
/// that ended it (06 §9.3 item 3). The effective `manipulation.editable`
/// folds in the ancestors of the last layout. `None` when `input.type` no
/// longer makes the thing a text input (I1). The paragraph direction is the
/// laid-out one.
fn mask_of(cx: &mut Cx<'_, '_>, thing: ThingId) -> Option<Rc<str>> {
    match cx.leaf(thing, leaf!("input.formatting.mask")) {
        Value::Text(mask) => Some(mask),
        _ => None,
    }
}

fn config_of(cx: &mut Cx<'_, '_>, thing: ThingId) -> Option<InputConfig> {
    let ancestors: Vec<ThingId> = cx.tree().chain(thing).skip(1).collect();
    let mut leaves = |leaf: Leaf| cx.leaf(thing, leaf);
    let kind = paragraph_kind(&mut leaves);
    let own = facts::manipulation_editable(&mut leaves);
    let rows = facts::input(&mut leaves, kind, own)?;
    let editable_subtree =
        own && ancestors.into_iter().all(|a| facts::manipulation_editable(&mut |leaf| cx.leaf(a, leaf)));
    Some(InputConfig {
        kind: rows.kind,
        editable: rows.editable,
        readonly: rows.readonly || !editable_subtree,
        secure: rows.secure,
        case: rows.case,
        max_length: rows.max_length,
        own_undo: !cx.program.history_bound(&cx.pipeline.geometry(), thing, leaf!("input.value")),
        rtl: cx.pipeline.entry_of(thing).is_some_and(|e| e.direction == layout::Direction::Rtl),
        os: cx.env.os,
    })
}

pub(super) fn source_can_receive(pipeline: &Pipeline, thing: ThingId) -> bool {
    Tree::new(pipeline).can_receive(thing)
}

impl InputState {
    fn assistive_visible(cx: &mut Cx<'_, '_>, thing: ThingId) -> bool {
        let Some(index) = cx.pipeline.entries.iter().position(|entry| entry.thing == thing) else {
            return false;
        };
        if !cx.pipeline.input_allowed(index) || !cx.tree().shown(thing) {
            return false;
        }
        let chain: Vec<_> = cx.tree().chain(thing).collect();
        !chain
            .into_iter()
            .any(|thing| cx.leaf(thing, leaf!("accessibility.semantics.hidden")) == Value::Boolean(true))
    }
    pub(super) fn assistive_input(&mut self, cx: &mut Cx<'_, '_>, target: Option<ThingId>) {
        let target = target.filter(|thing| Self::assistive_visible(cx, *thing));
        self.window.set_assistive(target, cx.t);
    }
    fn sync_assistive_cursor(&mut self, cx: &mut Cx<'_, '_>) {
        let current = self.window.assistive();
        let next = current.filter(|thing| Self::assistive_visible(cx, *thing));
        if next != current {
            self.window.set_assistive(next, cx.t);
        }
        if self.assistive_cursor == next {
            return;
        }
        if let Some(old) = self.assistive_cursor
            && cx.program.mounted(old).unwrap_or_else(|| cx.pipeline.entry_of(old).is_some())
        {
            cx.readout(old, "accessibility.focus", Value::Boolean(false));
        }
        if let Some(next) = next {
            cx.readout(next, "accessibility.focus", Value::Boolean(true));
        }
        self.assistive_cursor = next;
    }
    pub(super) fn project_assistive_task(&mut self, cx: &mut Cx<'_, '_>) {
        if self.assistive_cursor == self.window.assistive() {
            return;
        }
        cx.begin(TaskKind::FollowUp { activation: false });
        self.sync_assistive_cursor(cx);
        cx.end();
    }
}

#[cfg(test)]
impl InputState {
    pub(super) fn oracle_controls(
        &self,
        thing: &mut impl FnMut(ThingId) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::engine::oracle::{modifiers, point, tag};
        use crate::interaction::{
            focus::oracle_target,
            pointer::{oracle_event, oracle_follow_up},
        };
        use crate::runtime::oracle::{boolean, optional, real, record, sequence, text, uint};
        record([
            ("extended-owned-input", self.oracle_remaining(thing)),
            ("pointer", self.pointer.oracle_snapshot(thing)),
            ("hover", self.hover.oracle_snapshot(thing)),
            ("focus", self.focus.oracle_snapshot(thing)),
            ("focus-revision", uint(self.focus_revision)),
            ("window-revision", uint(self.window_revision)),
            // focus_observed is a Pipeline cache revision, not a semantic owner.
            ("destination-root", optional(self.destination_root, &mut *thing)),
            (
                "destination-focus",
                sequence(self.destination_focus.iter().map(|(root, f)| {
                    record([("root", thing(*root)), ("focus", optional(*f, |f| oracle_target(f, thing)))])
                })),
            ),
            ("space-armed", optional(self.space_armed, &mut *thing)),
            ("position", optional(self.position, point)),
            ("last-position", optional(self.last_position, point)),
            ("delta", point(self.delta)),
            ("hit", optional(self.hit, &mut *thing)),
            ("committed", optional(self.committed, &mut *thing)),
            ("focus-modality", tag(self.focus_modality)),
            (
                "touches",
                sequence(
                    self.touches.iter().map(|(id, p)| record([("id", uint(*id)), ("position", point(*p))])),
                ),
            ),
            (
                "touch-pinch",
                optional(self.touch_pinch, |(scale, started)| {
                    record([("scale-bits", uint(u64::from(scale.to_bits()))), ("started", boolean(started))])
                }),
            ),
            (
                "text-press",
                optional(self.text_press.as_ref(), |p| {
                    record([
                        ("pointer", uint(p.pointer)),
                        ("input", uint(p.input)),
                        (
                            "focus",
                            optional(p.focus, |(t, revision)| {
                                record([("thing", thing(t)), ("revision", uint(revision))])
                            }),
                        ),
                    ])
                }),
            ),
            (
                "typeahead",
                sequence(self.typeahead.iter().map(|(t, (s, time))| {
                    record([("thing", thing(*t)), ("text", text(s)), ("time", real(*time))])
                })),
            ),
            ("reveal", optional(self.reveal, |f| oracle_target(f, thing))),
            (
                "queue",
                sequence(self.queue.iter().map(|n| match n {
                    Next::NavigationBack => text("navigation-back"),
                    Next::Pointer(p) => oracle_follow_up(p, thing),
                    Next::DoubleClick(e) => {
                        record([("kind", text("double-click")), ("event", oracle_event(e, thing))])
                    }
                    Next::Context { position, button, pointer_type, modifiers: m, kind, origin } => record([
                        ("kind", text("context")),
                        ("position", point(*position)),
                        ("button", tag(button)),
                        ("pointer-type", tag(pointer_type)),
                        ("modifiers", modifiers(*m)),
                        ("menu-kind", tag(kind)),
                        ("origin", optional(*origin, &mut *thing)),
                    ]),
                    Next::KeyClick { target, modifiers: m } => record([
                        ("kind", text("key-click")),
                        ("target", thing(*target)),
                        ("modifiers", modifiers(*m)),
                    ]),
                })),
            ),
        ])
    }
}

#[cfg(test)]
impl InputState {
    pub(super) fn oracle_values(&self) -> Vec<(&'static str, ThingId, &Value)> {
        self.oracle_drag_values()
    }
    pub(super) fn oracle_focus_operands(&self) -> Vec<&crate::runtime::FocusRequest> {
        self.focus_requests.iter().map(|f| &f.request).collect()
    }
    fn oracle_remaining(
        &self,
        thing: &mut impl FnMut(ThingId) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::engine::oracle::{modifiers, point, point64, rect64, tag};
        use crate::interaction::focus::Restore;
        use crate::runtime::oracle::{boolean, optional, real, record, sequence, text, uint};
        fn motion(
            m: &PointerMotion,
            thing: &mut impl FnMut(ThingId) -> crate::runtime::OracleValue,
        ) -> crate::runtime::OracleValue {
            record([
                ("raw", point64(m.raw)),
                (
                    "scrolls",
                    sequence(m.scrolls.iter().map(|(t, (p, z))| {
                        record([("thing", thing(*t)), ("offset", point64(*p)), ("zoom", real(*z))])
                    })),
                ),
                ("last-pointer", point(m.last_pointer)),
            ])
        }
        fn pointer(p: &PointerInput) -> crate::runtime::OracleValue {
            record([
                ("kind", tag(p.kind)),
                ("id", uint(p.pointer)),
                ("type", tag(p.pointer_type)),
                ("button", optional(p.button, tag)),
                ("buttons", sequence(p.buttons.iter().map(tag))),
                ("position", point(p.position)),
                ("pressure-bits", uint(u64::from(p.pressure.to_bits()))),
                ("modifiers", modifiers(p.modifiers)),
            ])
        }
        fn activation(a: FocusActivation) -> crate::runtime::OracleValue {
            match a {
                FocusActivation::Input { id, window } => {
                    record([("input", uint(id)), ("window", uint(window))])
                }
                FocusActivation::TouchPress(id) => record([("touch-press", uint(id))]),
            }
        }
        let mut shown: Vec<_> = self.focus_shown.iter().collect();
        shown.sort_by_key(|(t, _)| **t);
        let mut releases: Vec<_> = self.text_releases.iter().collect();
        releases.sort_by_key(|(id, _)| **id);
        let mut activations: Vec<_> = self.text_activations.iter().collect();
        activations.sort_by_key(|(id, _)| **id);
        record([
            ("selection", self.selection.oracle_snapshot(thing)),
            ("window", self.window.oracle_snapshot()),
            (
                "focus-chain",
                sequence(self.focus_chain.iter().map(|(t, s)| {
                    record([
                        ("thing", thing(*t)),
                        (
                            "scope",
                            optional(s.as_ref(), |s| {
                                record([
                                    ("trap", boolean(s.trap)),
                                    ("navigation", optional(s.navigation, tag)),
                                    ("wrap", boolean(s.wrap)),
                                    ("typeahead", boolean(s.typeahead)),
                                    ("entry", tag(s.entry)),
                                    (
                                        "restore",
                                        match s.restore {
                                            Restore::Previous => text("previous"),
                                            Restore::Skip => text("skip"),
                                            Restore::Thing(t) => record([("thing", thing(t))]),
                                        },
                                    ),
                                ])
                            }),
                        ),
                    ])
                })),
            ),
            (
                "foreign-focus-members",
                sequence(self.foreign_focus_members.iter().map(|(t, v)| {
                    record([("thing", thing(*t)), ("target", super::window_focus::oracle_target(v))])
                })),
            ),
            (
                "focus-shown",
                sequence(
                    shown.into_iter().map(|(t, v)| record([("thing", thing(*t)), ("shown", boolean(*v))])),
                ),
            ),
            (
                "focus-values",
                sequence(
                    self.focus_values
                        .iter()
                        .map(|(t, v)| record([("thing", thing(*t)), ("value", boolean(*v))])),
                ),
            ),
            (
                "pending-focus-activations",
                sequence(self.focus_requests.iter().map(|f| optional(f.activation, activation))),
            ),
            (
                "text-releases",
                sequence(releases.into_iter().map(|(press, (release, window))| {
                    record([("press", uint(*press)), ("release", uint(*release)), ("window", uint(*window))])
                })),
            ),
            (
                "text-activations",
                sequence(activations.into_iter().map(|(id, (t, revision))| {
                    record([("id", uint(*id)), ("thing", thing(*t)), ("revision", uint(*revision))])
                })),
            ),
            ("wheel", self.wheel.oracle_snapshot(thing)),
            ("pinch", self.pinch.oracle_snapshot(thing)),
            ("scroll-motion", self.scroll_motion.oracle_snapshot(thing)),
            (
                "texts",
                sequence(
                    self.texts
                        .iter()
                        .map(|(t, m)| record([("thing", thing(*t)), ("model", m.oracle_snapshot())])),
                ),
            ),
            ("text-scroll", record([("x", real(self.text_scroll.x)), ("y", real(self.text_scroll.y))])),
            ("touch-handles", optional(self.touch_handles, &mut *thing)),
            (
                "text-handle-drag",
                optional(self.text_handle_drag.as_ref(), |d| {
                    record([
                        ("thing", thing(d.thing)),
                        ("anchor", optional(d.anchor, |a| uint(a as u64))),
                        ("offset", point(d.offset)),
                        ("pointer", pointer(&d.pointer)),
                    ])
                }),
            ),
            (
                "selected-text-press",
                optional(self.selected_text_press.as_ref(), |p| p.oracle_snapshot(thing)),
            ),
            ("window-text", optional(self.window_text.as_ref(), |s| s.oracle_snapshot(thing))),
            ("touch-rotation", optional(self.touch_rotation.as_ref(), |r| r.oracle_snapshot())),
            ("rotation-target", optional(self.rotation_target, &mut *thing)),
            (
                "rotation-value",
                optional(self.rotation_value, |(angle, p)| {
                    record([("angle-bits", uint(u64::from(angle.to_bits()))), ("position", point(p))])
                }),
            ),
            (
                "bar-drag",
                optional(self.bar_drag.as_ref(), |d| {
                    record([
                        ("scroller", thing(d.scroller)),
                        ("vertical", boolean(d.vertical)),
                        ("start", point64(d.start)),
                    ])
                }),
            ),
            ("drag", self.oracle_drag(thing)),
            (
                "drag-press",
                optional(self.drag_press, |(pointer, input)| {
                    record([("pointer", uint(pointer)), ("input", uint(input))])
                }),
            ),
            (
                "moving",
                optional(self.moving.as_ref(), |m| {
                    record([
                        ("thing", thing(m.thing)),
                        ("axis", tag(m.axis)),
                        ("start", rect64(m.start)),
                        ("bounds", optional(m.bounds, rect64)),
                        ("motion", motion(&m.motion, thing)),
                        ("offset", point64(m.offset)),
                        ("center", point64(m.center)),
                        ("key", optional(m.key.as_deref(), text)),
                    ])
                }),
            ),
            (
                "resizing",
                optional(self.resizing.as_ref(), |r| {
                    record([
                        ("thing", thing(r.thing)),
                        ("zone", tag(r.zone)),
                        ("start", rect64(r.start)),
                        ("proportional", boolean(r.proportional)),
                        ("motion", motion(&r.motion, thing)),
                        ("offset", point64(r.offset)),
                    ])
                }),
            ),
            (
                "rotating",
                optional(self.rotating.as_ref(), |r| {
                    record([
                        ("thing", thing(r.thing)),
                        ("pivot", point64(r.pivot)),
                        ("x", point64(r.x)),
                        ("y", point64(r.y)),
                        ("last", real(r.last)),
                        ("raw", real(r.raw)),
                        ("angle", real(r.angle)),
                        ("pointer", boolean(r.pointer)),
                    ])
                }),
            ),
            (
                "press-zone",
                optional(self.press_zone, |(t, z)| record([("thing", thing(t)), ("zone", tag(z))])),
            ),
            ("press-position", optional(self.press_position, point)),
            ("scroll-move", boolean(self.scroll_move)),
            ("pointer-input", optional(self.pointer_input.as_ref(), pointer)),
            ("autoscroll-at", optional(self.autoscroll_at, real)),
            (
                "menu",
                optional(self.menu.as_ref(), |m| {
                    record([
                        ("target", thing(m.target)),
                        ("token", uint(m.token)),
                        ("kind", tag(m.kind)),
                        ("position", point(m.position)),
                        ("focus-revision", uint(m.focus_revision)),
                        ("window-selection", boolean(m.window_selection)),
                        ("selection-lease", optional(m.selection_lease, uint)),
                    ])
                }),
            ),
            ("menu-token", uint(self.menu_token)),
            ("focused-at-menu", optional(self.focused_at_menu, &mut *thing)),
            (
                "written",
                record([
                    ("scroll-active", sequence(self.written.scroll_active.iter().copied().map(&mut *thing))),
                    ("scroll-momentum", optional(self.written.scroll_momentum, &mut *thing)),
                    ("hovered", sequence(self.written.hovered.iter().copied().map(&mut *thing))),
                    ("captured", sequence(self.written.captured.iter().copied().map(&mut *thing))),
                    ("pressed", sequence(self.written.pressed.iter().copied().map(&mut *thing))),
                    ("focus-within", sequence(self.written.focus_within.iter().copied().map(&mut *thing))),
                    ("focused", optional(self.written.focused, &mut *thing)),
                    (
                        "focused-run",
                        optional(self.written.focused_run, |(t, i)| {
                            record([("thing", thing(t)), ("run", uint(i as u64))])
                        }),
                    ),
                    ("focus-visible", optional(self.written.focus_visible, &mut *thing)),
                    ("editing", optional(self.written.editing, &mut *thing)),
                ]),
            ),
        ])
    }
}
