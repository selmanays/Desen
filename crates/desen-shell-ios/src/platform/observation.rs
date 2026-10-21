//! What UIKit itself delivered to one view, for development evidence
//! (`native-tests` feature): with `DESEN_OBSERVE` set at launch
//! (`SIMCTL_CHILD_DESEN_OBSERVE=1`), independent of `DESEN_SMOKE`, the view
//! counts its touches by phase, its scene's four lifecycle callbacks, its
//! display link's and timer's firings and its ticks, the main-thread steps
//! of a paste, and after each tick whether the core moved or zoomed any
//! scroller, and says them on stderr as names, counts and booleans only.
//!
//! It only reads. Every message reaches the engine once and its reply goes
//! back unchanged; the session is built as `Session::open_with_bindings`
//! builds it, with the same two renderers, and only the core is wrapped.
//! The counts live in the view's state, on the main thread, for the view's
//! lifetime; the core it drives shares them. A paste's background
//! completion is not observed. Nothing a person typed, pasted or signed in
//! with is said: no text, no clipboard, no session or input dump.
//!
//! - A touch counts only when UIKit's own touch handlers deliver it: the
//!   smoke's driver inputs never reach them.
//! - `requested` and `empty` are the user's paste in `pasteItemProviders:`:
//!   `requested - empty` pastes started a provider's load, whose
//!   completion may come late, or with no text or an error. `arrived`,
//!   `accepted` and `refused` are `desenPasted:` on the main thread, which
//!   the smoke also calls directly: `accepted` is the branch where the
//!   paste's ticket was still the open focus's, and `main` the thread it
//!   ran on, not evidence that the core applied the text or that anything
//!   on screen changed.
//! - `sent` focused and suspended are what the session last sent; the core
//!   applies them on its next tick.
//! - `frame changed` compares the damaged pixels; it is no scroll evidence
//!   alone. With the flag set, a run is no timing evidence.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use desen_core::engine::Engine;
use desen_core::engine::scene::ThingId;
use desen_frame::{EditCommand, EditMenuKind, Message, MessageBody, PointerPhase};
use desen_render_cpu::Renderer;
use desen_shell::host::{Core, Host, Reply};
use desen_shell_native::driver::Driver;
use desen_shell_native::load::Archives;
use desen_shell_native::session::{Session, Ticked};
use desen_shell_native::storage::DataDir;

use super::ffi::{BOOL, Object};
use super::frames::Frames;
use super::objc::{Id, MainThread, Message as _, bool_of, sel, send};
use super::view::{DesenView, state_of};
use crate::runtime::report;

/// How often a changed count is said while a touch is down.
const QUIET: Duration = Duration::from_secs(1);

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("DESEN_OBSERVE").is_some())
}

/// What one line says, compared to tell whether anything changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Counts {
    down: u64,
    moved: u64,
    up: u64,
    cancel: u64,
    paused: Option<bool>,
    fired: u64,
    timer: u64,
    ticks: u64,
    requested: u64,
    empty: u64,
    arrived: u64,
    accepted: u64,
    refused: u64,
    /// Every accepted paste's branch ran on the main thread.
    main: Option<bool>,
    offsets: u64,
    zooms: u64,
    frame_changed: bool,
    menu_presented: u64,
    menu_dismissed: u64,
    menu_accepted: u64,
    menu_refused: u64,
    /// The open text session as the core sent it: its value's length in
    /// code points, its selection, and the first 8 bytes of the value's
    /// sha256 (never the value itself); `None` for a secure session.
    text: Option<(u64, u32, u32, u64)>,
}

impl Counts {
    fn line(&self) -> String {
        let b = |v: Option<bool>| v.map_or("none", |v| if v { "true" } else { "false" });
        format!(
            "observation: touch down {} move {} up {} cancel {}; link paused {} fired {} timer {} ticks {}; \
             paste requested {} empty {} arrived {} accepted {} refused {} main {}; \
             camera offset {} zoom {}; frame changed {}; \
             menu presented {} dismissed {} accepted {} refused {}; text {}",
            self.down,
            self.moved,
            self.up,
            self.cancel,
            b(self.paused),
            self.fired,
            self.timer,
            self.ticks,
            self.requested,
            self.empty,
            self.arrived,
            self.accepted,
            self.refused,
            b(self.main),
            self.offsets,
            self.zooms,
            self.frame_changed,
            self.menu_presented,
            self.menu_dismissed,
            self.menu_accepted,
            self.menu_refused,
            self.text.map_or("none".to_string(), |(points, start, end, hash)| format!(
                "code points {points} selection {start}..{end} value sha256 {hash:016x}"
            )),
        )
    }

    fn touching(&self) -> bool {
        self.down > self.up + self.cancel
    }
}

/// The last frame's pixels, to compare the next one's damage with.
#[derive(Default)]
struct Kept {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

struct Shared {
    counts: Cell<Counts>,
    said: Cell<Option<(Counts, Instant)>>,
    kept: RefCell<Kept>,
}

/// One view's observation: its state holds it and the core it drives
/// shares it. Off, it is nothing and every call returns at once.
pub struct Observed(Option<Rc<Shared>>);

/// A paste step on the main thread.
pub enum Paste {
    Requested,
    Empty,
    Arrived,
    Accepted,
    Refused,
}

impl Observed {
    /// A view's observation: counting when `DESEN_OBSERVE` is set.
    pub fn start() -> Observed {
        if !on() {
            return Observed(None);
        }
        report("observation: started");
        Observed(Some(Rc::new(Shared {
            counts: Cell::new(Counts::default()),
            said: Cell::new(None),
            kept: RefCell::new(Kept::default()),
        })))
    }

    /// The session `Session::open_with_bindings` opens, its core watched.
    pub fn open(&self, t: f64, archives: Archives, data: DataDir, bindings: Option<Vec<u8>>) -> Session {
        let Some(shared) = &self.0 else { return Session::open_with_bindings(t, archives, data, bindings) };
        // `Session::open_with_bindings`'s own host, with the engine wrapped.
        let core =
            Watched { engine: Engine::new(), shared: shared.clone(), last: Vec::new(), now: Vec::new() };
        let host = Host::new(Box::new(core), Box::new(Renderer::new()), Box::new(Renderer::new()));
        Session::with_host_bindings(host, t, archives, data, bindings)
    }

    fn change(&self, f: impl FnOnce(&mut Counts)) {
        if let Some(shared) = &self.0 {
            let mut counts = shared.counts.get();
            f(&mut counts);
            shared.counts.set(counts);
        }
    }

    /// Says the counts when they changed: at once when `now` or no touch
    /// is down, else at most once a second.
    fn say(&self, now: bool) {
        let Some(shared) = &self.0 else { return };
        let counts = shared.counts.get();
        let at = Instant::now();
        let due = match shared.said.get() {
            Some((said, _)) if said == counts => false,
            Some((_, when)) => now || !counts.touching() || at.duration_since(when) >= QUIET,
            None => true,
        };
        if due {
            report(&counts.line());
            shared.counts.set(Counts { frame_changed: false, ..counts });
            shared.said.set(Some((Counts { frame_changed: false, ..counts }, at)));
        }
    }

    /// A pointer input UIKit's touch handlers made.
    pub fn touched(&self, kind: PointerPhase) {
        self.change(|c| match kind {
            PointerPhase::Down => c.down += 1,
            PointerPhase::Move => c.moved += 1,
            PointerPhase::Up => c.up += 1,
            PointerPhase::Cancel => c.cancel += 1,
            PointerPhase::Leave => {}
        });
        if matches!(kind, PointerPhase::Up | PointerPhase::Cancel) {
            self.say(true);
        }
    }

    /// A scene lifecycle callback, after the view took it in.
    fn scene(&self, callback: &str, driver: &Driver) {
        if self.0.is_none() {
            return;
        }
        let sent =
            driver.with_session(|s| s.environment().map(|e| (e.window_focused, e.suspended))).flatten();
        let b = |v: Option<bool>| v.map_or("none", |v| if v { "true" } else { "false" });
        report(&format!(
            "observation: scene {callback} sent focused {} suspended {}",
            b(sent.map(|s| s.0)),
            b(sent.map(|s| s.1))
        ));
        self.say(true);
    }

    /// After the frames were scheduled: whether the display link waits.
    pub fn scheduled(&self, frames: &Frames) {
        if self.0.is_none() {
            return;
        }
        // SAFETY: the link is a live CADisplayLink the clone retains;
        // `-isPaused` returns BOOL; main thread.
        let paused = frames
            .link()
            .map(|link| bool_of(unsafe { send::<_, BOOL>(link.as_ptr(), sel!(c"isPaused"), ()) }));
        self.change(|c| c.paused = paused);
    }

    /// The display link (`vsync`) or the timer fired.
    pub fn fired(&self, vsync: bool) {
        self.change(|c| if vsync { c.fired += 1 } else { c.timer += 1 });
    }

    /// A tick ran; its damage is compared with the kept frame.
    pub fn ticked(&self, driver: &Driver, ticked: &Ticked) {
        let Some(shared) = &self.0 else { return };
        let changed = ticked.frame.as_ref().filter(|f| !f.damage.is_empty()).is_some_and(|frame| {
            let Ok(mut kept) = shared.kept.try_borrow_mut() else { return false };
            driver.with_session(|s| compare(&mut kept, s.pixels(), frame)).unwrap_or(false)
        });
        self.change(|c| {
            c.ticks += 1;
            c.frame_changed |= changed;
        });
        self.say(false);
    }

    /// A paste step; `Accepted` also records whether it ran on the main
    /// thread.
    fn paste(&self, step: Paste) {
        let main = MainThread::get().is_ok();
        self.change(|c| match step {
            Paste::Requested => c.requested += 1,
            Paste::Empty => c.empty += 1,
            Paste::Arrived => c.arrived += 1,
            Paste::Accepted => {
                c.accepted += 1;
                c.main = Some(c.main.unwrap_or(true) && main);
            }
            Paste::Refused => c.refused += 1,
        });
        if matches!(step, Paste::Accepted | Paste::Refused | Paste::Empty) {
            self.say(true);
        }
    }
}

/// What UIKit did with the edit menu: counted from its own delegate calls
/// and from the actions it ran, for the development checks; names and
/// counts only.
#[derive(Default)]
pub struct MenuSeen {
    pub presented: Cell<u64>,
    /// The generation UIKit last called `willPresent` for.
    pub last_presented: Cell<u64>,
    pub dismissed: Cell<u64>,
    pub accepted: Cell<u64>,
    pub refused: Cell<u64>,
    /// The core's `edit-menu` requests and closes the view took in.
    pub requested: Cell<u64>,
    pub closes: Cell<u64>,
    /// The last request's kind and commands, as the core sent them.
    pub last_request: RefCell<Option<(EditMenuKind, Vec<EditCommand>)>>,
    /// The menus the delegate returned when UIKit asked for one, by
    /// generation: what UIKit presents and holds. Each keeps its actions,
    /// which keep the link, never the view.
    pub given: RefCell<Vec<(u64, Id<Object>)>>,
    /// Marks this view's state freed.
    pub freed: FreedMark,
}

/// A check's marker of one view: set when that view's state is freed, so
/// a result is never another view's. The check keeps it outside the view;
/// it holds nothing of the view.
#[derive(Default)]
pub struct FreedMark(RefCell<Option<Rc<Cell<bool>>>>);

impl FreedMark {
    /// The marker the check keeps.
    pub fn watch(&self) -> Rc<Cell<bool>> {
        let marker = Rc::new(Cell::new(false));
        if let Ok(mut slot) = self.0.try_borrow_mut() {
            *slot = Some(marker.clone());
        }
        marker
    }
}

impl Drop for FreedMark {
    fn drop(&mut self) {
        if let Some(marker) = self.0.get_mut().take() {
            marker.set(true);
        }
    }
}

/// A core request the view took in: `Some` for `edit-menu`, `None` for
/// `edit-menu-close`.
pub(super) fn menu_request(state: &super::view::ViewState, request: Option<(EditMenuKind, &[EditCommand])>) {
    let seen = &state.menu_seen;
    match request {
        Some((kind, commands)) => {
            seen.requested.set(seen.requested.get() + 1);
            if let Ok(mut last) = seen.last_request.try_borrow_mut() {
                *last = Some((kind, commands.to_vec()));
            }
        }
        None => seen.closes.set(seen.closes.get() + 1),
    }
}

/// The menu the delegate gave UIKit for `generation`, retained.
pub(super) fn menu_given(state: &super::view::ViewState, generation: u64, menu: *mut Object) {
    // SAFETY: the delegate's live +0 menu; retained here.
    let Some(menu) = (unsafe { Id::retain(menu) }) else { return };
    if let Ok(mut given) = state.menu_seen.given.try_borrow_mut() {
        given.retain(|(g, _)| *g != generation);
        given.push((generation, menu));
    }
}

/// After a tick's requests, when observing: the open text session's
/// length, selection and value hash. A secure session is `none`: nothing of
/// it is read or computed.
pub(super) fn text(state: &super::view::ViewState) {
    if state.observed.0.is_none() {
        return;
    }
    let text = state.text.try_borrow().ok().and_then(|t| {
        t.session().filter(|s| !s.secure).map(|s| {
            let hash = desen_core::base::sha256::sha256(s.value.as_bytes());
            let prefix =
                u64::from_be_bytes([hash[0], hash[1], hash[2], hash[3], hash[4], hash[5], hash[6], hash[7]]);
            (s.value.chars().count() as u64, s.selection.start, s.selection.end, prefix)
        })
    });
    state.observed.change(|c| c.text = text);
    state.observed.say(false);
}

/// An edit-menu event: UIKit's `willPresent`, `willDismiss`, or an action
/// it ran, accepted or refused by its generation.
pub enum MenuEvent {
    Presented(u64),
    Dismissed(u64),
    Chose { generation: u64, accepted: bool },
}

/// Records an edit-menu event for the checks and, when observing, says it.
pub(super) fn menu(state: &super::view::ViewState, event: MenuEvent) {
    let seen = &state.menu_seen;
    let bump = |cell: &Cell<u64>| cell.set(cell.get() + 1);
    match event {
        MenuEvent::Presented(generation) => {
            bump(&seen.presented);
            seen.last_presented.set(generation);
            state.observed.change(|c| c.menu_presented += 1);
        }
        MenuEvent::Dismissed(_) => {
            bump(&seen.dismissed);
            state.observed.change(|c| c.menu_dismissed += 1);
        }
        MenuEvent::Chose { accepted: true, .. } => {
            bump(&seen.accepted);
            state.observed.change(|c| c.menu_accepted += 1);
        }
        MenuEvent::Chose { accepted: false, .. } => {
            bump(&seen.refused);
            state.observed.change(|c| c.menu_refused += 1);
        }
    }
    state.observed.say(true);
}

/// A scene lifecycle callback `view` took in.
pub fn scene(callback: &str, view: &DesenView) {
    if let Some(state) = state_of(view.as_object()) {
        state.observed.scene(callback, &state.driver);
    }
}

/// A paste step of the view `this`, on the main thread; for the text
/// input bridge only, which has the view's own pointer.
pub(super) fn paste(this: *mut Object, step: Paste) {
    if let Some(state) = state_of(this) {
        state.observed.paste(step);
    }
}

/// Whether the damaged spans of `pixels` differ from `kept`, which then
/// holds them; another size counts as changed and is kept whole.
fn compare(kept: &mut Kept, pixels: &[u8], frame: &desen_shell::host::FrameReport) -> bool {
    let whole = frame.width as usize * frame.height as usize * 4;
    if (kept.width, kept.height) != (frame.width, frame.height) || kept.pixels.len() != whole {
        let Some(all) = pixels.get(..whole) else { return false };
        *kept = Kept { width: frame.width, height: frame.height, pixels: all.to_vec() };
        return true;
    }
    let stride = frame.width as usize * 4;
    let mut changed = false;
    for rect in &frame.damage {
        let (x, width) = (rect.x as usize * 4, rect.width as usize * 4);
        for row in rect.y as usize..rect.y.saturating_add(rect.height) as usize {
            let start = row.saturating_mul(stride).saturating_add(x);
            let span = start..start.saturating_add(width);
            let (Some(new), Some(old)) = (pixels.get(span.clone()), kept.pixels.get_mut(span)) else {
                continue;
            };
            if new != old {
                old.copy_from_slice(new);
                changed = true;
            }
        }
    }
    changed
}

/// The engine, and after each tick a look at every scroller's offset and
/// zoom.
struct Watched {
    engine: Engine,
    shared: Rc<Shared>,
    /// Each scroller's offset and zoom after the last tick, by thing.
    last: Vec<(ThingId, [u64; 3])>,
    now: Vec<(ThingId, [u64; 3])>,
}

impl Core for Watched {
    fn send(&mut self, message: Message) -> Reply {
        let tick = matches!(message.body, MessageBody::Tick);
        let reply = self.engine.send(message);
        if tick {
            self.look();
        }
        reply
    }
}

impl Watched {
    fn look(&mut self) {
        let pipeline = self.engine.pipeline();
        self.now.clear();
        for thing in pipeline.things() {
            let scroll = pipeline.node_of(thing).and_then(|node| pipeline.layout().node(node)?.scroll);
            if let Some(scroll) = scroll {
                self.now.push((
                    thing,
                    [scroll.offset.x.to_bits(), scroll.offset.y.to_bits(), scroll.zoom.to_bits()],
                ));
            }
        }
        self.now.sort_unstable_by_key(|(thing, _)| *thing);
        let (mut offsets, mut zooms) = (0, 0);
        for (thing, now) in &self.now {
            let Ok(at) = self.last.binary_search_by_key(thing, |(t, _)| *t) else { continue };
            let ([x, y, zoom], Some((_, [last_x, last_y, last_zoom]))) = (*now, self.last.get(at)) else {
                continue;
            };
            offsets += u64::from((x, y) != (*last_x, *last_y));
            zooms += u64::from(zoom != *last_zoom);
        }
        std::mem::swap(&mut self.last, &mut self.now);
        if offsets + zooms > 0 {
            let mut counts = self.shared.counts.get();
            counts.offsets += offsets;
            counts.zooms += zooms;
            self.shared.counts.set(counts);
        }
    }
}
