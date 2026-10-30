//! The iOS shell's development checks (`native-tests` feature): with
//! `DESEN_SMOKE` set at launch (`SIMCTL_CHILD_DESEN_SMOKE=1`), the app
//! runs them in the real UIKit runtime of the simulator or a device, says
//! each on stderr and ends with exit status 0 when all passed.
//!
//! - `abi`: the HTTP delegate and the view's text input have the
//!   encodings Foundation's and UIKit's protocols declare.
//! - `http`: a real request to `DESEN_SMOKE_HTTP` through `NSURLSession`:
//!   a head, its body and exactly one end.
//! - `download`: an HTTPS download of `DESEN_SMOKE_DOWNLOAD` to disk whose
//!   bytes have the SHA-256 `DESEN_SMOKE_DOWNLOAD_SHA256`; both are
//!   required.
//! - `focus`: a touch at `DESEN_SMOKE_FIELD` (`x,y` in points) opens a
//!   text session and makes the view the first responder. Field points
//!   are measured for a viewport: `DESEN_SMOKE_FIELD` and
//!   `DESEN_SMOKE_OTHER_FIELD` for `DESEN_SMOKE_VIEWPORT` (`w,h`, before a
//!   field edits), `DESEN_SMOKE_EDIT_FIELD` and
//!   `DESEN_SMOKE_EDIT_OTHER_FIELD` for `DESEN_SMOKE_EDIT_VIEWPORT` (while
//!   a field edits and the keyboard shows), and `DESEN_SMOKE_ALT_FIELD`
//!   and `DESEN_SMOKE_ALT_OTHER_FIELD` for `DESEN_SMOKE_ALT_VIEWPORT` (a
//!   third one, as another keyboard leaves it). A touch on a field takes the
//!   point measured for the settled viewport and waits while there is
//!   none; a set whose viewport is no size, or whose point lies outside
//!   it, is a setup error before any touch. A touch comes up where it
//!   went down.
//! - `type`: the calls UIKit's keyboard makes (`insertText:`,
//!   `deleteBackward`, `setMarkedText:selectedRange:`, `unmarkText`,
//!   `setSelectedTextRange:`), with Turkish letters, an emoji and a
//!   Japanese composition, as the core's session sees them.
//! - `paste`: a paste's text that arrives for the open focus goes in; one
//!   that arrives after a touch moved the focus elsewhere, before any
//!   tick ran that touch, goes nowhere (`DESEN_SMOKE_OTHER_FIELD`).
//! - `menu`: first a plain tap refocuses the first field, which the paste
//!   step left for the other one, and once its editable session, the
//!   first responder and the editing viewport are there the caret goes to
//!   its start, with nothing selected; then a long press makes the core
//!   ask for its edit menu and UIKit
//!   presents it (its `willPresent`); the word it selected stays once the
//!   press ended and a tick ran; Select All, run through UIKit, selects
//!   the whole value in the core's session; an older menu's kept action is
//!   refused after a newer menu in the same session, after UIKit dismissed
//!   it with no close from the core, and after a close when the focus
//!   moved; the secure field's menu has no Cut or Copy. Every menu checked
//!   is the one UIKit asked the delegate for, equal to the core's request.
//!   No clipboard.
//! - `menu-teardown`: a view of the check's own presents a menu for real,
//!   then closes and is released: its state is freed (its `dealloc` ran) and
//!   its kept action reaches nothing.
//!
//! These are selector calls in the real runtime, not keyboard evidence:
//! UIKit's keyboard, its hardware key handling and the user's touches are
//! not in them.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use desen_core::base::sha256::{sha256, to_hex};
use desen_frame::{
    EditCommand, EditMenuKind, Header, HttpMethod, HttpRequest, InputKind, Modifiers, Point, PointerButton,
    PointerInput, PointerPhase, PointerType, ResponsePart, TextInputSession,
};
use desen_shell_apple::platform::block;
use desen_shell_apple::platform::http::{DownloadPart, HttpClient, check_delegate};
use desen_shell_native::driver::Pending;

use super::ffi::{BOOL, Object};
use super::foundation::{NSDate, NSRunLoop, NSString, NSTimer};
use super::objc::{
    ClassBuilder, ClassRef, Error, Id, Message, NSRange, Sel, autoreleasepool, bool_of, ivar_offset, method,
    object_type, sel, send,
};
use super::text;
use super::view::{DesenView, after_messages, state_of, tick_now};
use crate::runtime::report;

object_type!(DesenIosSmoke);

type Id_ = *mut Object;

const STEP_S: f64 = 0.05;
const DEADLINE: Duration = Duration::from_secs(60);

struct Smoke {
    view: Id<DesenView>,
    step: Cell<usize>,
    stage: Cell<u32>,
    started: Cell<Instant>,
    http: RefCell<HttpClient>,
    parts: RefCell<Vec<ResponsePart>>,
    downloads: RefCell<HttpClient>,
    /// The field's value when typing began.
    base: RefCell<String>,
    /// What the `menu` step keeps between stages.
    menu: RefCell<MenuRun>,
    /// What the current step waits for, said if it never comes.
    waiting: RefCell<String>,
    /// What the `close-resources` step keeps between stages.
    close: RefCell<CloseRun>,
    timer: RefCell<Option<Id<NSTimer>>>,
}

type Step = fn(&Smoke) -> Result<bool, String>;

const STEPS: [(&str, Step); 10] = [
    ("abi", abi),
    ("http", http),
    ("download", download),
    ("focus", focus),
    ("type", type_text),
    ("paste", paste),
    ("menu", menu),
    ("close-resources", close_resources),
    ("menu-reference", menu_reference),
    ("menu-teardown", menu_teardown),
];

/// Steps the http check waits after the first terminal part for a late
/// second one.
const SETTLE_STEPS: u32 = 10;

static CLASS: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();

fn class() -> Result<(ClassRef, isize), Error> {
    CLASS
        .get_or_init(|| {
            let mut builder = ClassBuilder::new(c"DesenIosSmoke", ClassRef::get(c"NSObject")?)?;
            builder.add_ivar::<*mut c_void>(c"desenSmoke")?;
            let step = method(c"desenSmokeStep:", step as extern "C" fn(Id_, Sel, Id_));
            // SAFETY: an NSTimer target's method takes the timer.
            unsafe { builder.add_method(&step)? };
            let cls = builder.register();
            Ok((cls, ivar_offset(cls, c"desenSmoke")?))
        })
        .clone()
}

/// Starts the checks when `DESEN_SMOKE` is set; the object and its state
/// live until the process ends.
pub fn start(view: &DesenView) -> Result<(), Error> {
    if std::env::var_os("DESEN_SMOKE").is_none() {
        return Ok(());
    }
    let (cls, offset) = class()?;
    // SAFETY: `+new` is +1; the state pointer ivar is ours; the object is
    // kept for the run (leaked on purpose: the run ends the process).
    let object = unsafe {
        let object: Id_ = send(cls.as_object(), sel!(c"new"), ());
        let object = Id::<Object>::from_owned(object).ok_or(Error::Nil("+[DesenIosSmoke new]"))?;
        let view = Id::<DesenView>::retain(view.as_object().cast()).ok_or(Error::Nil("the view"))?;
        let smoke = Box::new(Smoke {
            view,
            step: Cell::new(0),
            stage: Cell::new(0),
            started: Cell::new(Instant::now()),
            http: RefCell::new(HttpClient::default()),
            parts: RefCell::new(Vec::new()),
            downloads: RefCell::new(HttpClient::default()),
            base: RefCell::new(String::new()),
            menu: RefCell::new(MenuRun::default()),
            waiting: RefCell::new(String::new()),
            close: RefCell::new(CloseRun::default()),
            timer: RefCell::new(None),
        });
        object.as_ptr().cast::<u8>().offset(offset).cast::<*mut Smoke>().write(Box::into_raw(smoke));
        object.autorelease()
    };
    // SAFETY: the smoke object answers `desenSmokeStep:` with one object.
    let timer = unsafe { NSTimer::repeating(STEP_S, object, sel!(c"desenSmokeStep:"))? };
    timer.set_fire_date(&*NSDate::from_now(STEP_S)?);
    NSRunLoop::main()?.add_common(&timer);
    // SAFETY: as above; the state outlives the timer.
    if let Some(smoke) = unsafe { smoke_of(object) } {
        *smoke.timer.borrow_mut() = Some(timer);
    }
    report("smoke: started");
    Ok(())
}

/// # Safety
/// `object` is the live smoke object.
unsafe fn smoke_of<'a>(object: Id_) -> Option<&'a Smoke> {
    let Some(Ok((_, offset))) = CLASS.get() else { return None };
    // SAFETY: the caller vouches for the object; the ivar holds the box.
    unsafe { object.cast::<u8>().offset(*offset).cast::<*const Smoke>().read().as_ref() }
}

extern "C" fn step(this: Id_, _cmd: Sel, _timer: Id_) {
    autoreleasepool(|| {
        // SAFETY: the timer's target is the live smoke object.
        let Some(smoke) = (unsafe { smoke_of(this) }) else { return };
        let index = smoke.step.get();
        let Some((name, run)) = STEPS.get(index) else {
            report("smoke: ok");
            std::process::exit(0);
        };
        match run(smoke) {
            Ok(false) if smoke.started.get().elapsed() < DEADLINE => {}
            Ok(false) => {
                let waiting = smoke.waiting.borrow();
                let waiting =
                    if waiting.is_empty() { String::new() } else { format!(", waiting for {waiting}") };
                fail(&format!("{name}: no answer within {DEADLINE:?}{waiting}"))
            }
            Ok(true) => {
                report(&format!("smoke: {name}: ok ({} ms)", smoke.started.get().elapsed().as_millis()));
                smoke.step.set(index + 1);
                smoke.stage.set(0);
                smoke.waiting.borrow_mut().clear();
                smoke.started.set(Instant::now());
            }
            Err(error) => fail(&format!("{name}: {error}")),
        }
    })
}

fn fail(message: &str) {
    report(&format!("smoke: {message}"));
    std::process::exit(1);
}

fn abi(smoke: &Smoke) -> Result<bool, String> {
    check_delegate().map_err(|e| format!("HTTP delegate: {e}"))?;
    text::check_methods().map_err(|e| format!("text input: {e}"))?;
    super::drop::check_methods().map_err(|e| format!("external drop: {e}"))?;
    super::view::check_outgoing_drag_methods().map_err(|e| format!("outgoing drag: {e}"))?;
    super::view::check_outgoing_drag_early_contact(&smoke.view)
        .map_err(|e| format!("outgoing drag early contact: {e}"))?;
    Ok(true)
}

fn http(smoke: &Smoke) -> Result<bool, String> {
    if smoke.stage.get() == 0 {
        let url = std::env::var("DESEN_SMOKE_HTTP").map_err(|_| "DESEN_SMOKE_HTTP is not set")?;
        smoke
            .http
            .borrow_mut()
            .send(HttpRequest {
                id: 9001,
                method: HttpMethod::Get,
                url,
                headers: vec![Header { name: "Accept".into(), value: "application/json".into() }],
                body: None,
                credentials: Vec::new(),
                cookies: false,
                stream: None,
                timeout: 10_000,
            })
            .map_err(|e| e.to_string())?;
        smoke.stage.set(1);
        return Ok(false);
    }
    let mut parts = smoke.parts.borrow_mut();
    parts.extend(smoke.http.borrow_mut().take().into_iter().map(|r| r.part));
    let ends = parts.iter().filter(|p| matches!(p, ResponsePart::End | ResponsePart::Error { .. })).count();
    if ends == 0 {
        return Ok(false);
    }
    // After the first terminal part, the client is drained again for
    // SETTLE_STEPS more steps: a late second terminal would come then.
    let stage = smoke.stage.get();
    if stage < SETTLE_STEPS {
        smoke.stage.set(stage + 1);
        return Ok(false);
    }
    let (status, bytes) = match parts.as_slice() {
        [ResponsePart::Head { status, .. }, body @ .., ResponsePart::End] => {
            let bytes: usize = body
                .iter()
                .map(|p| match p {
                    ResponsePart::Chunk { bytes } => Ok(bytes.len()),
                    other => Err(format!("unexpected part {other:?}")),
                })
                .sum::<Result<usize, String>>()?;
            (*status, bytes)
        }
        other => return Err(format!("parts {other:?}")),
    };
    if ends != 1 {
        return Err(format!("{ends} terminal parts"));
    }
    report(&format!("smoke: http: status {status}, {bytes} body bytes, one end"));
    Ok(true)
}

fn download(smoke: &Smoke) -> Result<bool, String> {
    let url = std::env::var("DESEN_SMOKE_DOWNLOAD").map_err(|_| "DESEN_SMOKE_DOWNLOAD is not set")?;
    let expected =
        std::env::var("DESEN_SMOKE_DOWNLOAD_SHA256").map_err(|_| "DESEN_SMOKE_DOWNLOAD_SHA256 is not set")?;
    if smoke.stage.get() == 0 {
        smoke.downloads.borrow_mut().download(9002, url).map_err(|e| e.to_string())?;
        smoke.stage.set(1);
        return Ok(false);
    }
    for reply in smoke.downloads.borrow_mut().take_downloads() {
        match reply.part {
            DownloadPart::Progress(_) => {}
            DownloadPart::Error(reason) => return Err(format!("failed: {reason:?}")),
            DownloadPart::File(path) => {
                let bytes =
                    std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
                let hash = to_hex(&sha256(&bytes));
                report(&format!("smoke: download: {} bytes, sha256 {hash}", bytes.len()));
                if expected != hash {
                    return Err(format!("sha256 {hash}, expected {expected}"));
                }
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn session(smoke: &Smoke) -> Option<TextInputSession> {
    let state = state_of(smoke.view.as_object())?;
    state.text.try_borrow().ok()?.session().cloned()
}

fn touch(smoke: &Smoke, kind: PointerPhase, at: Point) {
    touch_view(smoke.view.as_object(), kind, at);
}

/// A touch as UIKit's handlers make one, on `view`.
fn touch_view(view: Id_, kind: PointerPhase, at: Point) {
    let Some(state) = state_of(view) else { return };
    let pressed = kind == PointerPhase::Down;
    state.driver.push(Pending::Input(InputKind::Pointer(PointerInput {
        kind,
        pointer: 900,
        pointer_type: PointerType::Touch,
        button: Some(PointerButton::Primary),
        buttons: if pressed { vec![PointerButton::Primary] } else { Vec::new() },
        position: at,
        pressure: 0.0,
        modifiers: Modifiers::default(),
    })));
    after_messages(state);
}

fn point(name: &str) -> Result<Point, String> {
    let field = std::env::var(name).map_err(|_| format!("{name} is not set"))?;
    let (x, y) = field.split_once(',').ok_or(format!("{name} is x,y"))?;
    Ok(Point {
        x: x.trim().parse().map_err(|_| format!("{name} x"))?,
        y: y.trim().parse().map_err(|_| format!("{name} y"))?,
    })
}

/// A viewport size `w,h` in logical px, from the environment.
fn size(name: &str) -> Result<(f64, f64), String> {
    let value = std::env::var(name).map_err(|_| format!("{name} is not set"))?;
    let (w, h) = value.split_once(',').ok_or(format!("{name} is w,h"))?;
    Ok((
        w.trim().parse().map_err(|_| format!("{name} w"))?,
        h.trim().parse().map_err(|_| format!("{name} h"))?,
    ))
}

/// The view's viewport once it settled: the platform's latest reading,
/// which the core has too; none while a change is on its way.
fn settled_viewport(smoke: &Smoke) -> Option<(f64, f64)> {
    let state = state_of(smoke.view.as_object())?;
    state
        .driver
        .with_session(|s| {
            let (read, sent) = (s.readings()?.viewport, s.environment()?.viewport);
            ((read.width, read.height) == (sent.width, sent.height)).then_some((read.width, read.height))
        })
        .flatten()
}

/// The point of a field (`FIELD` or `OTHER_FIELD`) measured for the
/// settled viewport: from the set of `DESEN_SMOKE_VIEWPORT`, of
/// `DESEN_SMOKE_EDIT_VIEWPORT` or of `DESEN_SMOKE_ALT_VIEWPORT`. None,
/// saying what the step waits for,
/// while the viewport is not settled or no set was measured for it; an
/// error for a set whose viewport is no size or whose point lies
/// outside it.
fn measured(smoke: &Smoke, field: &str) -> Result<Option<Point>, String> {
    let a_size = |(w, h): (f64, f64)| w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0;
    let Some(now) = settled_viewport(smoke).filter(|&now| a_size(now)) else {
        *smoke.waiting.borrow_mut() = "a settled viewport".into();
        return Ok(None);
    };
    for set in ["DESEN_SMOKE_", "DESEN_SMOKE_EDIT_", "DESEN_SMOKE_ALT_"] {
        let (w, h) = size(&format!("{set}VIEWPORT"))?;
        if !a_size((w, h)) {
            return Err(format!("{set}VIEWPORT {w},{h} is no viewport size"));
        }
        if (w, h) != now {
            continue;
        }
        let at = point(&format!("{set}{field}"))?;
        let (x, y) = (f64::from(at.x), f64::from(at.y));
        if !(x.is_finite() && y.is_finite() && (0.0..w).contains(&x) && (0.0..h).contains(&y)) {
            return Err(format!("{set}{field} {x},{y} lies outside its viewport {w},{h}"));
        }
        smoke.waiting.borrow_mut().clear();
        return Ok(Some(at));
    }
    *smoke.waiting.borrow_mut() = format!("field points measured for the viewport {},{}", now.0, now.1);
    Ok(None)
}

fn focus(smoke: &Smoke) -> Result<bool, String> {
    if smoke.stage.get() == 0 {
        let Some(at) = measured(smoke, "FIELD")? else { return Ok(false) };
        touch(smoke, PointerPhase::Down, at);
        touch(smoke, PointerPhase::Up, at);
        smoke.stage.set(1);
        return Ok(false);
    }
    let Some(session) = session(smoke) else { return Ok(false) };
    // SAFETY: the view is live; `-isFirstResponder` returns BOOL.
    let first = bool_of(unsafe { send::<_, BOOL>(smoke.view.as_object(), sel!(c"isFirstResponder"), ()) });
    if !session.editable || session.readonly || !first {
        return Err(format!(
            "editable {}, readonly {}, first responder {first}",
            session.editable, session.readonly
        ));
    }
    // SAFETY: the view's traits getters return NSInteger.
    let keyboard: isize = unsafe { send(smoke.view.as_object(), sel!(c"keyboardType"), ()) };
    report(&format!("smoke: focus: keyboard type {keyboard}, {} code points", session.value.chars().count()));
    Ok(true)
}

/// What UIKit's keyboard sends, one call per stage, and the value the
/// core's next session must hold after it.
fn type_text(smoke: &Smoke) -> Result<bool, String> {
    let view = smoke.view.as_object();
    let stage = smoke.stage.get();
    if stage == 0 {
        *smoke.base.borrow_mut() = session(smoke).map(|s| s.value).unwrap_or_default();
    }
    let base = smoke.base.borrow().clone();
    let expected = [
        format!("{base}ğüş😀"),
        format!("{base}ğüş"),
        format!("{base}ğüşにほ"),
        format!("{base}ğüşにほ"),
        format!("{base}ğüşにほ"),
    ];
    if stage % 2 == 1 {
        let index = (stage / 2) as usize;
        let Some(now) = session(smoke) else { return Ok(false) };
        let want = &expected[index];
        if now.value != *want {
            return Ok(false);
        }
        let composing = now.preedit.is_some();
        if (index == 2) != composing {
            return Err(format!("after call {index} the composition is {composing}"));
        }
        let caret = base.chars().count() as u32 + 1;
        if index == 4 && (now.selection.start, now.selection.end) != (caret, caret) {
            return Ok(false);
        }
        if index + 1 == expected.len() {
            report(&format!("smoke: type: {} code points as the core holds them", now.value.chars().count()));
            return Ok(true);
        }
        smoke.stage.set(stage + 1);
        return Ok(false);
    }
    let index = (stage / 2) as usize;
    // SAFETY: the view is live; each selector is the UITextInput or
    // UIKeyInput method it names, with its declared argument types.
    unsafe {
        match index {
            0 => {
                let text = NSString::new("ğüş😀").map_err(|e| e.to_string())?;
                send::<_, ()>(view, sel!(c"insertText:"), (text.as_object(),));
            }
            1 => send::<_, ()>(view, sel!(c"deleteBackward"), ()),
            2 => {
                let text = NSString::new("にほ").map_err(|e| e.to_string())?;
                send::<_, ()>(
                    view,
                    sel!(c"setMarkedText:selectedRange:"),
                    (text.as_object(), NSRange { location: 2, length: 0 }),
                );
            }
            3 => send::<_, ()>(view, sel!(c"unmarkText"), ()),
            _ => {
                let start: Id_ = send(view, sel!(c"beginningOfDocument"), ());
                let offset = base.encode_utf16().count() as isize + 1;
                let caret: Id_ = send(view, sel!(c"positionFromPosition:offset:"), (start, offset));
                let range: Id_ = send(view, sel!(c"textRangeFromPosition:toPosition:"), (caret, caret));
                send::<_, ()>(view, sel!(c"setSelectedTextRange:"), (range,));
            }
        }
    }
    smoke.stage.set(stage + 1);
    Ok(false)
}

/// `desenPasted:` with `[focus, text]` as the item provider's completion
/// sends it, the focus being the open session's ticket plus one.
fn pasted(smoke: &Smoke, focus: usize, text: &str) -> Result<(), String> {
    let (Ok(number), Ok(array)) = (ClassRef::get(c"NSNumber"), ClassRef::get(c"NSArray")) else {
        return Err("no NSNumber or NSArray".into());
    };
    let text = NSString::new(text).map_err(|e| e.to_string())?;
    // SAFETY: `+numberWithUnsignedLong:` is +0; `+arrayWithObjects:count:`
    // takes two live objects and is +0; `desenPasted:` takes the array.
    unsafe {
        let focus: Id_ = send(number.as_object(), sel!(c"numberWithUnsignedLong:"), (focus,));
        let objects = [focus, text.as_object()];
        let message: Id_ =
            send(array.as_object(), sel!(c"arrayWithObjects:count:"), (objects.as_ptr(), 2usize));
        send::<_, ()>(smoke.view.as_object(), sel!(c"desenPasted:"), (message,));
    }
    Ok(())
}

fn focus_ticket(smoke: &Smoke) -> Option<usize> {
    let state = state_of(smoke.view.as_object())?;
    state.text.try_borrow().ok()?.ticket().map(|t| t.0 as usize + 1)
}

fn paste(smoke: &Smoke) -> Result<bool, String> {
    let stage = smoke.stage.get();
    match stage {
        0 => {
            // The paste replaces the selection, as the core does.
            let now = session(smoke).ok_or("no open session")?;
            let chars: Vec<char> = now.value.chars().collect();
            let (start, end) = (now.selection.start as usize, now.selection.end as usize);
            let want: String = chars[..start.min(chars.len())]
                .iter()
                .chain("+p".chars().collect::<Vec<_>>().iter())
                .chain(chars[end.min(chars.len())..].iter())
                .collect();
            *smoke.base.borrow_mut() = want;
            let focus = focus_ticket(smoke).ok_or("no ticket")?;
            pasted(smoke, focus, "+p")?;
            smoke.stage.set(1);
            Ok(false)
        }
        1 => {
            let want = smoke.base.borrow().clone();
            if session(smoke).map(|s| s.value) != Some(want) {
                return Ok(false);
            }
            // The race: a touch on the other field waits in the engine's
            // queue when the text for the first field arrives. Its point is
            // the one for the viewport now, taken before the first field's
            // ticket.
            let Some(other) = measured(smoke, "OTHER_FIELD")? else { return Ok(false) };
            let focus = focus_ticket(smoke).ok_or("no ticket")?;
            *smoke.base.borrow_mut() = session(smoke).map(|s| s.value).unwrap_or_default();
            touch(smoke, PointerPhase::Down, other);
            touch(smoke, PointerPhase::Up, other);
            pasted(smoke, focus, "LATE")?;
            smoke.stage.set(2);
            Ok(false)
        }
        _ => {
            let Some(now) = session(smoke) else { return Ok(false) };
            if now.value.contains("LATE") {
                return Err("a paste for the field that lost focus went to the field that got it".into());
            }
            if focus_ticket(smoke).is_none() || now.value == *smoke.base.borrow() {
                // Still the first field's session: the touch has not opened
                // the other one yet.
                if stage > 40 {
                    return Err("the other field never opened".into());
                }
                smoke.stage.set(stage + 1);
                return Ok(false);
            }
            report(&format!(
                "smoke: paste: the late text was dropped; the other field holds {} code points",
                now.value.chars().count()
            ));
            Ok(true)
        }
    }
}

/// What the `menu` step keeps between its stages.
#[derive(Default)]
struct MenuRun {
    /// UIKit's `willPresent` count before a long press.
    before: u64,
    /// The generation under test.
    generation: u64,
    /// A count to compare with after an action.
    mark: u64,
    /// An older menu's Select All action, kept.
    kept: Option<Id<Object>>,
    /// The focus ticket when the first menu's action was kept: the text
    /// session the newer menus must share, and the focus move must leave.
    ticket: Option<usize>,
    /// The core's `edit-menu` requests before the first long press.
    requests: u64,
    /// The focus ticket, the core's requests and closes before an action
    /// that must be refused: none of them may change.
    quiet: (Option<usize>, u64, u64),
    /// The other field's selection before a refused action.
    selection: (u32, u32),
    polls: u32,
    /// The point a touch went down at: it comes up there, whatever the
    /// viewport did meanwhile.
    at: Option<Point>,
    /// The menu step's preparation: 0 before its refocusing tap, 1 while
    /// the first field comes back, 2 done.
    prep: u8,
    /// The teardown check's own view and its link.
    probe: Option<Id<DesenView>>,
    probe_link: Option<Id<Object>>,
    /// The probe's interaction, as an address to look for, never sent to.
    probe_interaction: usize,
    /// The probe's own window and controller, when it has them.
    probe_window: Option<ProbeWindow>,
    /// The probe's own marker, set when its state is freed.
    marker: Option<Rc<Cell<bool>>>,
    /// Every probe's marker, the toolkit reference's and the teardown's,
    /// read on every later tick.
    markers: Vec<(String, Marker)>,
    /// Where each probe was first seen freed: the probe and stage of the
    /// tick that saw it.
    seen_freed: Vec<Option<String>>,
    /// What the probe showed before its result.
    facts: Vec<String>,
    /// Each probe's result.
    teardown: Vec<String>,
    /// The probes whose native view outlived their wait, and what was
    /// checked when each was seen freed later.
    later: Vec<Later>,
    later_results: Vec<String>,
    /// The toolkit reference's view, delegate and interaction, and each
    /// of its probes' results.
    ref_view: Option<Id<Object>>,
    ref_delegate: Option<Id<Object>>,
    ref_interaction: Option<Id<Object>>,
    reference: Vec<String>,
}

/// A probe's own marker of its view's end.
enum Marker {
    /// A Desen view's: set when that view's state is freed.
    State(Rc<Cell<bool>>),
    /// A plain view's: a weak reference the check owns.
    Weak(WeakMark),
}

impl Marker {
    fn freed(&self) -> bool {
        match self {
            Marker::State(marker) => marker.get(),
            Marker::Weak(weak) => weak.freed(),
        }
    }
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_initWeak(location: *mut Id_, object: Id_) -> Id_;
    fn objc_loadWeakRetained(location: *mut Id_) -> Id_;
    fn objc_destroyWeak(location: *mut Id_);
}

/// A weak reference to one object: the runtime clears it when that object
/// deallocates; it never keeps the object. Boxed, so its slot never moves.
struct WeakMark(Box<Cell<Id_>>);

impl WeakMark {
    fn new(object: Id_) -> WeakMark {
        let slot = Box::new(Cell::new(std::ptr::null_mut()));
        // SAFETY: a fresh slot at a stable address; `object` is live.
        unsafe { objc_initWeak(slot.as_ptr(), object) };
        WeakMark(slot)
    }

    fn freed(&self) -> bool {
        // SAFETY: the slot was initialised by `objc_initWeak`; a loaded
        // object is +1 and released at once.
        unsafe {
            let object = objc_loadWeakRetained(self.0.as_ptr());
            if object.is_null() {
                return true;
            }
            super::ffi::objc_release(object);
        }
        false
    }
}

impl Drop for WeakMark {
    fn drop(&mut self) {
        // SAFETY: the slot was initialised by `objc_initWeak`.
        unsafe { objc_destroyWeak(self.0.as_ptr()) };
    }
}

/// Notes where each marker was first seen set: `now` names the probe and
/// stage of the tick that saw it.
fn note_freed(run: &mut MenuRun, now: &str) {
    for ((_, marker), seen) in run.markers.iter().zip(run.seen_freed.iter_mut()) {
        if seen.is_none() && marker.freed() {
            *seen = Some(now.to_string());
        }
    }
}

struct Seen {
    presented: u64,
    last: u64,
    dismissed: u64,
    accepted: u64,
    refused: u64,
    requested: u64,
    closes: u64,
}

/// What UIKit and the core did with a view's edit menu.
fn seen_of(view: Id_) -> Option<Seen> {
    let state = state_of(view)?;
    let s = &state.menu_seen;
    Some(Seen {
        presented: s.presented.get(),
        last: s.last_presented.get(),
        dismissed: s.dismissed.get(),
        accepted: s.accepted.get(),
        refused: s.refused.get(),
        requested: s.requested.get(),
        closes: s.closes.get(),
    })
}

/// The menu UIKit asked the delegate for when it presented `generation`:
/// its items' titles and actions, retained. Nothing here asks the delegate.
fn given_items(view: Id_, generation: u64) -> Result<Vec<(String, Id<Object>)>, String> {
    let state = state_of(view).ok_or("no view state")?;
    let menu = state
        .menu_seen
        .given
        .try_borrow()
        .map_err(|_| "busy")?
        .iter()
        .find(|(g, _)| *g == generation)
        .map(|(_, menu)| menu.as_ptr())
        .ok_or(format!("UIKit asked for no menu of generation {generation}"))?;
    // SAFETY: the kept menu is a live UIMenu; `-children` is a +0 NSArray
    // of UIActions, each with a +0 title.
    unsafe {
        let children: Id_ = send(menu, sel!(c"children"), ());
        let count: usize = send(children, sel!(c"count"), ());
        let mut items = Vec::new();
        for index in 0..count {
            let child: Id_ = send(children, sel!(c"objectAtIndex:"), (index,));
            let title: Id_ = send(child, sel!(c"title"), ());
            let title = NSString::retained(title).map(|t| t.to_string_lossy()).unwrap_or_default();
            items.push((title, Id::retain(child).ok_or("a nil item")?));
        }
        Ok(items)
    }
}

/// The core's last `edit-menu` request as the view took it in.
fn last_request(view: Id_) -> Option<(EditMenuKind, Vec<EditCommand>)> {
    state_of(view)?.menu_seen.last_request.try_borrow().ok()?.clone()
}

/// What the core asks for on a long press (input.rs edit_menu): Cut and
/// Copy with a selection on a field that is not secure, Paste on an
/// editable field, Select All always.
fn expected(selected: bool, secure: bool) -> Vec<EditCommand> {
    let mut commands = Vec::new();
    if selected && !secure {
        commands.extend([EditCommand::Cut, EditCommand::Copy]);
    }
    commands.extend([EditCommand::Paste, EditCommand::SelectAll]);
    commands
}

/// The presented menu of `generation` is exactly the core's last request,
/// which is a callout of `want`; returns its Select All action.
fn check_menu(view: Id_, generation: u64, want: &[EditCommand]) -> Result<Id<Object>, String> {
    let (kind, commands) = last_request(view).ok_or("no edit-menu request")?;
    if kind != EditMenuKind::Callout || commands != want {
        return Err(format!("the core asked for {kind:?} {commands:?}, not a callout of {want:?}"));
    }
    let items = given_items(view, generation)?;
    let titles: Vec<&str> = items.iter().map(|(t, _)| t.as_str()).collect();
    let wanted: Vec<&str> = commands.iter().map(|&c| crate::edit_menu::item(c).0).collect();
    if titles != wanted {
        return Err(format!("UIKit's menu holds {titles:?}, the request {wanted:?}"));
    }
    items.into_iter().find(|(t, _)| t == "Select All").map(|(_, a)| a).ok_or("no Select All".into())
}

/// Runs a kept menu action the way UIKit runs a chosen one.
fn perform(action: &Id<Object>) {
    // SAFETY: a UIAction is a UIMenuLeaf; `-performWithSender:target:`
    // (iOS 16) takes two objects, nil here, and runs its handler.
    unsafe {
        send::<_, ()>(
            action.as_ptr(),
            sel!(c"performWithSender:target:"),
            (std::ptr::null_mut::<Object>(), std::ptr::null_mut::<Object>()),
        )
    };
}

/// The caret at the start of the open field, through UITextInput.
fn caret_at_start(smoke: &Smoke) {
    let view = smoke.view.as_object();
    // SAFETY: the view's UITextInput methods; `-beginningOfDocument` and
    // `-textRangeFromPosition:toPosition:` return +0 objects.
    unsafe {
        let start: Id_ = send(view, sel!(c"beginningOfDocument"), ());
        let range: Id_ = send(view, sel!(c"textRangeFromPosition:toPosition:"), (start, start));
        send::<_, ()>(view, sel!(c"setSelectedTextRange:"), (range,));
    }
}

fn menu(smoke: &Smoke) -> Result<bool, String> {
    let stage = smoke.stage.get();
    let view = smoke.view.as_object();
    let seen = seen_of(view).ok_or("no view state")?;
    let mut run = smoke.menu.borrow_mut();
    let next = |stage: u32| {
        smoke.stage.set(stage);
        Ok(false)
    };
    let quiet = |smoke: &Smoke, seen: &Seen| (focus_ticket(smoke), seen.requested, seen.closes);
    match stage {
        // A long press on the field: the core asks for its callout. First a
        // plain tap refocuses the first field, which the paste step left for
        // the other one; the hold starts from its caret at the start, with
        // nothing selected.
        0 => {
            if run.prep == 0 {
                let Some(at) = measured(smoke, "FIELD")? else { return Ok(false) };
                touch(smoke, PointerPhase::Down, at);
                touch(smoke, PointerPhase::Up, at);
                run.prep = 1;
                return Ok(false);
            }
            if run.prep == 1 {
                let editing = session(smoke).is_some_and(|s| s.editable && !s.readonly && !s.secure);
                let edit_viewport = size("DESEN_SMOKE_EDIT_VIEWPORT")?;
                if !editing || !first_responder(view) || settled_viewport(smoke) != Some(edit_viewport) {
                    *smoke.waiting.borrow_mut() = format!(
                        "the refocused first field: editing {editing}, first responder {}, viewport {:?}",
                        first_responder(view),
                        settled_viewport(smoke)
                    );
                    return Ok(false);
                }
                caret_at_start(smoke);
                tick_now(state_of(view).ok_or("no view state")?);
                let now = session(smoke).ok_or("no open session")?;
                if now.selection.start != now.selection.end {
                    return Err(format!(
                        "the refocused first field keeps a selection {}..{} before the long press",
                        now.selection.start, now.selection.end
                    ));
                }
                run.prep = 2;
            }
            let Some(field) = measured(smoke, "FIELD")? else { return Ok(false) };
            let seen = seen_of(view).ok_or("no view state")?;
            run.before = seen.presented;
            run.requests = seen.requested;
            run.at = Some(field);
            touch(smoke, PointerPhase::Down, field);
            next(1)
        }
        1 => {
            if seen.presented == run.before {
                *smoke.waiting.borrow_mut() = format!(
                    "UIKit's willPresent after the long press; {} presented, {} edit-menu requests from the core since the press",
                    seen.presented - run.before,
                    seen.requested - run.requests
                );
                return Ok(false);
            }
            // The long press selected a word (06 §5.8 item 3), which stays
            // once the press ended and a tick ran: nothing else moved it.
            let word = session(smoke).ok_or("no open session")?;
            let ticket = focus_ticket(smoke);
            if word.selection.start == word.selection.end || ticket.is_none() {
                return Err(format!(
                    "no selected word when UIKit presented the long press's menu: {}..{} of {} code points, ticket {}",
                    word.selection.start,
                    word.selection.end,
                    word.value.chars().count(),
                    ticket.is_some()
                ));
            }
            touch(smoke, PointerPhase::Up, run.at.take().ok_or("no down point")?);
            tick_now(state_of(view).ok_or("no view state")?);
            let now = session(smoke).ok_or("no open session")?;
            if now.value != word.value || now.selection != word.selection || focus_ticket(smoke) != ticket {
                return Err(format!(
                    "the word {}..{} became {}..{} once the press ended, same value {}, same ticket {}",
                    word.selection.start,
                    word.selection.end,
                    now.selection.start,
                    now.selection.end,
                    now.value == word.value,
                    focus_ticket(smoke) == ticket
                ));
            }
            run.generation = seen.last;
            let action =
                check_menu(view, seen.last, &expected(now.selection.start != now.selection.end, false))?;
            run.mark = seen.accepted;
            run.ticket = focus_ticket(smoke);
            if run.ticket.is_none() {
                return Err("no text session when the first menu's action was kept".into());
            }
            // The baseline for the fresh callout that Select All asks for.
            run.before = seen.presented;
            run.requests = seen.requested;
            perform(&action);
            run.kept = Some(action);
            next(2)
        }
        // Select All reached the core: the whole value is selected, and the
        // core asked for a fresh callout, which UIKit presented as a newer
        // generation in the same text session (09 §5.10 item 4).
        2 => {
            let now = session(smoke).ok_or("no open session")?;
            let len = now.value.chars().count() as u32;
            let whole = len > 0 && (now.selection.start, now.selection.end) == (0, len);
            let fresh =
                seen.requested > run.requests && seen.presented > run.before && seen.last > run.generation;
            if seen.accepted == run.mark || !whole || !fresh {
                *smoke.waiting.borrow_mut() = format!(
                    "the fresh callout after Select All; whole {whole}, {} presented, {} edit-menu requests since the action",
                    seen.presented - run.before,
                    seen.requested - run.requests
                );
                return Ok(false);
            }
            if focus_ticket(smoke) != run.ticket {
                return Err("the fresh callout came in another text session".into());
            }
            // The fresh menu's own Select All is only checked, never run:
            // the kept action stays the first menu's.
            check_menu(view, seen.last, &expected(true, false))?;
            run.generation = seen.last;
            caret_at_start(smoke);
            next(3)
        }
        // A newer menu in the same session: the older action is refused.
        3 => {
            let now = session(smoke).ok_or("no open session")?;
            if now.selection.start != now.selection.end {
                return Ok(false);
            }
            let Some(field) = measured(smoke, "FIELD")? else { return Ok(false) };
            run.before = seen.presented;
            run.at = Some(field);
            touch(smoke, PointerPhase::Down, field);
            next(4)
        }
        4 => {
            // The second long press's menu is a newer generation than the
            // fresh callout; a late willPresent of an older one does not count.
            if seen.presented == run.before || seen.last <= run.generation {
                return Ok(false);
            }
            touch(smoke, PointerPhase::Up, run.at.take().ok_or("no down point")?);
            if focus_ticket(smoke) != run.ticket {
                return Err("the newer menu came in another text session".into());
            }
            run.generation = seen.last;
            let now = session(smoke).ok_or("no open session")?;
            check_menu(view, seen.last, &expected(now.selection.start != now.selection.end, false))?;
            caret_at_start(smoke);
            run.polls = 0;
            next(5)
        }
        5 => {
            run.polls += 1;
            let now = session(smoke).ok_or("no open session")?;
            if run.polls < 10 || now.selection.start != now.selection.end {
                return Ok(false);
            }
            run.mark = seen.refused;
            run.quiet = quiet(smoke, &seen);
            if let Some(old) = run.kept.take() {
                perform(&old);
            }
            run.polls = 0;
            next(6)
        }
        6 => {
            run.polls += 1;
            if run.polls < 10 {
                return Ok(false);
            }
            let now = session(smoke).ok_or("no open session")?;
            if quiet(smoke, &seen) != run.quiet {
                return Err("the focus, a request or a close changed around the older action".into());
            }
            if seen.refused != run.mark + 1 || now.selection.start != now.selection.end {
                return Err("an older menu's action reached the core after a newer menu".into());
            }
            // UIKit dismisses the newer menu, with no close from the core and the same session.
            run.kept = Some(
                given_items(view, run.generation)?
                    .into_iter()
                    .find(|(t, _)| t == "Select All")
                    .map(|(_, a)| a)
                    .ok_or("no Select All")?,
            );
            let state = state_of(view).ok_or("no view state")?;
            let (_, interaction) = super::menu::parts_of(state).ok_or("no edit-menu bridge")?;
            run.mark = seen.dismissed;
            run.quiet = quiet(smoke, &seen);
            // SAFETY: `-dismissMenu` dismisses the presented menu.
            unsafe { send::<_, ()>(interaction, sel!(c"dismissMenu"), ()) };
            next(7)
        }
        7 => {
            let state = state_of(view).ok_or("no view state")?;
            let done = state.menu.try_borrow().is_ok_and(|m| !m.accept(run.generation));
            if seen.dismissed == run.mark || !done {
                return Ok(false);
            }
            run.mark = seen.refused;
            if let Some(old) = run.kept.take() {
                perform(&old);
            }
            run.polls = 0;
            next(8)
        }
        8 => {
            run.polls += 1;
            if run.polls < 10 {
                return Ok(false);
            }
            let now = session(smoke).ok_or("no open session")?;
            if quiet(smoke, &seen) != run.quiet {
                return Err(
                    "the focus, a request or a close changed around the dismissed menu's action".into()
                );
            }
            if seen.refused != run.mark + 1 || now.selection.start != now.selection.end {
                return Err("a dismissed menu's kept action reached the core".into());
            }
            let Some(field) = measured(smoke, "FIELD")? else { return Ok(false) };
            run.before = seen.presented;
            run.at = Some(field);
            touch(smoke, PointerPhase::Down, field);
            next(9)
        }
        // A close when the focus moves: the menu's action is refused.
        9 => {
            if seen.presented == run.before {
                return Ok(false);
            }
            // The other field's point for the viewport now, before this
            // stage acts.
            let Some(other) = measured(smoke, "OTHER_FIELD")? else { return Ok(false) };
            touch(smoke, PointerPhase::Up, run.at.take().ok_or("no down point")?);
            if focus_ticket(smoke) != run.ticket {
                return Err("the menu before the focus move came in another text session".into());
            }
            run.generation = seen.last;
            let now = session(smoke).ok_or("no open session")?;
            run.kept = Some(check_menu(
                view,
                seen.last,
                &expected(now.selection.start != now.selection.end, false),
            )?);
            run.mark = seen.closes;
            touch(smoke, PointerPhase::Down, other);
            touch(smoke, PointerPhase::Up, other);
            next(10)
        }
        10 => {
            if seen.closes == run.mark || focus_ticket(smoke).is_none() {
                return Ok(false);
            }
            if focus_ticket(smoke) == run.ticket {
                return Err("the focus move closed the menu in the same text session".into());
            }
            let now = session(smoke).ok_or("no open session")?;
            run.selection = (now.selection.start, now.selection.end);
            run.mark = seen.refused;
            if let Some(old) = run.kept.take() {
                perform(&old);
            }
            run.polls = 0;
            next(11)
        }
        11 => {
            run.polls += 1;
            if run.polls < 10 {
                return Ok(false);
            }
            let now = session(smoke).ok_or("no open session")?;
            if seen.refused != run.mark + 1 || (now.selection.start, now.selection.end) != run.selection {
                return Err("a closed menu's action reached the core".into());
            }
            let Some(other) = measured(smoke, "OTHER_FIELD")? else { return Ok(false) };
            run.before = seen.presented;
            run.at = Some(other);
            touch(smoke, PointerPhase::Down, other);
            next(12)
        }
        // The secure field's own menu: exactly Paste and Select All (09:472).
        _ => {
            if seen.presented == run.before {
                return Ok(false);
            }
            touch(smoke, PointerPhase::Up, run.at.take().ok_or("no down point")?);
            let now = session(smoke).ok_or("no open session")?;
            check_menu(view, seen.last, &expected(now.selection.start != now.selection.end, true))?;
            report(&format!(
                "smoke: menu: presented {}, dismissed {}, accepted {}, refused {}, requests {}, closes {}",
                seen.presented, seen.dismissed, seen.accepted, seen.refused, seen.requested, seen.closes
            ));
            Ok(true)
        }
    }
}

/// Whether `view` would take the focus.
fn can_focus(view: Id_) -> bool {
    // SAFETY: the view is live; `-canBecomeFirstResponder` returns BOOL.
    bool_of(unsafe { send::<_, BOOL>(view, sel!(c"canBecomeFirstResponder"), ()) })
}

/// Whether `view` is the first responder.
fn first_responder(view: Id_) -> bool {
    // SAFETY: the view is live; `-isFirstResponder` returns BOOL.
    bool_of(unsafe { send::<_, BOOL>(view, sel!(c"isFirstResponder"), ()) })
}

/// Whether `view`'s interactions hold the one at `address`.
fn has_interaction(view: Id_, address: usize) -> bool {
    // SAFETY: the view is live; `-interactions` is a +0 NSArray of live
    // interactions, compared by address only.
    unsafe {
        let all: Id_ = send(view, sel!(c"interactions"), ());
        let count: usize = send(all, sel!(c"count"), ());
        (0..count).any(|i| send::<_, Id_>(all, sel!(c"objectAtIndex:"), (i,)) as usize == address)
    }
}

/// A probe's own window and its controller, as the shell's scene has them.
type ProbeWindow = (Id<Object>, Id<Object>);

/// Makes a view of the check's own: inside the smoke's view, or as the
/// root view of its own window in the smoke's scene, made the way the
/// shell makes its scene's window (app.rs).
fn probe_view(smoke: &Smoke, own_window: bool) -> Result<(Id<DesenView>, Option<ProbeWindow>), String> {
    let mt = super::objc::MainThread::get().map_err(|e| e.to_string())?;
    let data = std::env::temp_dir().join("desen-smoke-teardown");
    let archives = desen_shell_native::load::Archives { given: None, bundled: None, build: None, app: None };
    let session = desen_shell_native::session::Session::open(
        0.0,
        archives,
        desen_shell_native::storage::DataDir::new(data),
    );
    let state = super::view::ViewState::new(
        session,
        desen_shell_native::clock::Clock::new(),
        super::observation::Observed::start(),
    );
    let probe = DesenView::new(mt, super::objc::NSRect::new(0.0, 0.0, 200.0, 100.0), state)
        .map_err(|e| e.to_string())?;
    if !own_window {
        // SAFETY: both views are live; `-addSubview:` retains the probe.
        unsafe { send::<_, ()>(smoke.view.as_object(), sel!(c"addSubview:"), (probe.as_object(),)) };
        return Ok((probe, None));
    }
    let window = window_for(smoke, probe.as_object())?;
    Ok((probe, Some(window)))
}

/// `view` as the root view of a new window in the smoke's scene, made the
/// way the shell makes its scene's window (app.rs).
fn window_for(smoke: &Smoke, view: Id_) -> Result<ProbeWindow, String> {
    let window_cls = ClassRef::get(c"UIWindow").map_err(|e| e.to_string())?;
    // SAFETY: the smoke's view is in its scene's window; `-window` and
    // `-windowScene` are +0; `+alloc` is +1 and `-initWithWindowScene:`
    // returns +1 or nil; main thread.
    let window = unsafe {
        let main: Id_ = send(smoke.view.as_object(), sel!(c"window"), ());
        let scene: Id_ = if main.is_null() { main } else { send(main, sel!(c"windowScene"), ()) };
        if scene.is_null() {
            return Err("the smoke's view has no window scene".into());
        }
        let raw: Id_ = send(window_cls.as_object(), sel!(c"alloc"), ());
        Id::<Object>::from_owned(send(raw, sel!(c"initWithWindowScene:"), (scene,)))
            .ok_or("-[UIWindow initWithWindowScene:] returned nil")?
    };
    // SAFETY: UIViewController's plain `-init` is its designated initializer.
    let controller: Id<Object> =
        unsafe { super::foundation::new_object(c"UIViewController") }.map_err(|e| e.to_string())?;
    // SAFETY: `-setView:` takes a UIView, `-setRootViewController:` a
    // UIViewController; `-makeKeyAndVisible` takes nothing.
    unsafe {
        send::<_, ()>(controller.as_ptr(), sel!(c"setView:"), (view,));
        send::<_, ()>(window.as_ptr(), sel!(c"setRootViewController:"), (controller.as_ptr(),));
        send::<_, ()>(window.as_ptr(), sel!(c"makeKeyAndVisible"), ());
    }
    Ok((window, controller))
}

/// The probes: none presents a menu; one is dismissed by UIKit before its
/// view closes; one closes while its menu is shown. Each runs inside the
/// smoke's view and again in its own window, closed the way the shell
/// closes its scene's window (app.rs `did_disconnect`).
const PROBES: [(&str, bool, bool, bool); 6] = [
    ("no menu", false, false, false),
    ("menu dismissed first", true, true, false),
    ("menu shown at close", true, false, false),
    ("own window, no menu", false, false, true),
    ("own window, menu dismissed first", true, true, true),
    ("own window, menu shown at close", true, false, true),
];

/// What the `close-resources` step keeps: the closed probe and its window,
/// held by the check as UIKit may hold a closed view, the weak marks on
/// its clients' delegates, and the text probe's ticket, menu and link.
#[derive(Default)]
struct CloseRun {
    probe: Option<(Id<DesenView>, ProbeWindow)>,
    /// This run's nonce of held requests, until it is cleaned up.
    nonce: Option<String>,
    marks: Vec<(&'static str, WeakMark)>,
    ticket: Option<desen_shell_apple::text_input::Ticket>,
    presented: u64,
    polls: u32,
    results: Vec<String>,
}

/// The general close fixture (`tests/fixtures/close-resources.desen`):
/// a text field and a read its screen asks for when it appears.
fn close_fixture() -> Result<Vec<u8>, String> {
    use desen_core::base::archive::{Archive, Entry};
    let files = [
        ("package.dsn", include_str!("../../tests/fixtures/close-resources.desen/package.dsn")),
        ("contract.dsn", include_str!("../../tests/fixtures/close-resources.desen/contract.dsn")),
        ("pages/close.dsn", include_str!("../../tests/fixtures/close-resources.desen/pages/close.dsn")),
    ];
    let entries = files
        .iter()
        .map(|(path, text)| Entry { path: (*path).into(), bytes: text.as_bytes().to_vec() })
        .collect();
    Archive::from_entries(entries)
        .map(|archive| archive.to_bytes())
        .map_err(|e| format!("the close fixture: {e:?}"))
}

/// A point inside the fixture's field, from its own layout: 16 px padding
/// around a field of an 18 px line with 12 px padding and a 2 px border.
const CLOSE_FIELD: Point = Point { x: 60.0, y: 39.0 };

/// The origin of the smoke's own local server.
fn smoke_origin() -> Result<String, String> {
    let url = std::env::var("DESEN_SMOKE_HTTP").map_err(|_| "DESEN_SMOKE_HTTP is not set")?;
    Ok(url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/"))
}

/// A probe with a live engine running the close fixture, with synthetic
/// bindings whose `api` is `api`, a release check against `registry` when
/// given, and a data folder of its own. It is the root view of its own
/// window in the smoke's scene, made as the shell makes its scene's window,
/// told the scene's real activation as the scene delegate tells its view,
/// attached and laid out: it launches and sends its first requests now.
fn live_probe(
    smoke: &Smoke,
    name: &str,
    api: &str,
    registry: Option<&str>,
) -> Result<(Id<DesenView>, ProbeWindow), String> {
    use desen_shell_native::{clock::Clock, load::Archives, session::Session, storage::DataDir};
    let mt = super::objc::MainThread::get().map_err(|e| e.to_string())?;
    let bindings = format!(
        r#"{{"desen":1,"package":"desen/close-resources","api":"{api}","cookies":false,"headers":{{}},"data":{{}},"actions":{{"current-user":{{"get":"/app/v1/current-user","errors":{{}}}}}}}}"#
    )
    .into_bytes();
    let build = match registry {
        Some(registry) => Some(desen_shell::update::Build::new(
            registry,
            bindings.clone(),
            desen_shell::update::Platform::Ios,
        )?),
        None => None,
    };
    let data = std::env::temp_dir().join(format!("desen-smoke-close-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let mut clock = Clock::new();
    let archives = Archives { given: Some(close_fixture()?), bundled: None, build, app: None };
    let session = Session::open_with_bindings(clock.now(), archives, DataDir::new(data), Some(bindings));
    let state = super::view::ViewState::new(session, clock, super::observation::Observed::start());
    // SAFETY: the smoke's view is live; `-bounds` returns CGRect.
    let bounds: super::objc::NSRect = unsafe { send(smoke.view.as_object(), sel!(c"bounds"), ()) };
    let probe = DesenView::new(mt, bounds, state).map_err(|e| e.to_string())?;
    let window = window_for(smoke, probe.as_object())?;
    probe.attach().map_err(|e| e.to_string())?;
    // SAFETY: the window is live; `-windowScene` is +0 and
    // `-activationState` an NSInteger (0: foreground active).
    let active = unsafe {
        let scene: Id_ = send(window.0.as_ptr(), sel!(c"windowScene"), ());
        !scene.is_null() && send::<_, isize>(scene, sel!(c"activationState"), ()) == 0
    };
    probe.set_active(active);
    // SAFETY: the probe is live in its window; `-layoutIfNeeded` lays it
    // out now, which launches it if it has not yet.
    unsafe { send::<_, ()>(probe.as_object(), sel!(c"layoutIfNeeded"), ()) };
    Ok((probe, window))
}

/// The smoke's window is key again, after a window of the check's own.
fn key_again(smoke: &Smoke) -> Result<(), String> {
    // SAFETY: the smoke's view is in its window; `-window` is +0,
    // `-makeKeyWindow` takes nothing, `-isKeyWindow` is BOOL.
    let key = unsafe {
        let main: Id_ = send(smoke.view.as_object(), sel!(c"window"), ());
        send::<_, ()>(main, sel!(c"makeKeyWindow"), ());
        bool_of(send::<_, BOOL>(main, sel!(c"isKeyWindow"), ()))
    };
    if key { Ok(()) } else { Err("the smoke's window is not key again".into()) }
}

/// A probe window hidden, as the shell's scene end hides its window.
fn hide(window: &ProbeWindow) {
    // SAFETY: the window is live; `-setHidden:` takes BOOL.
    unsafe { send::<_, ()>(window.0.as_ptr(), sel!(c"setHidden:"), (super::ffi::YES,)) };
}

/// A control request of the check to its own development server's held
/// requests (`tools/deployment/dev.py --test-holds`), answered before this
/// returns: the status and the body. Only these control requests go this
/// way; what is tested goes through the shell's own clients.
fn control(method: &str, path: &str) -> Result<(u16, String), String> {
    use std::io::{Read, Write};
    let origin = smoke_origin()?;
    let host = origin.trim_start_matches("http://");
    let address: std::net::SocketAddr = host.parse().map_err(|_| format!("{host} is no address"))?;
    // Short bounds, well inside the step's deadline.
    let bound = Duration::from_secs(2);
    let mut stream = std::net::TcpStream::connect_timeout(&address, bound)
        .map_err(|e| format!("the development server: {e}"))?;
    stream.set_read_timeout(Some(bound)).map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(bound)).map_err(|e| e.to_string())?;
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .map_err(|e| e.to_string())?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply).map_err(|e| e.to_string())?;
    let status = reply
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("no status from the development server")?;
    let body = reply.split_once("\r\n\r\n").map_or("", |(_, body)| body).to_string();
    Ok((status, body))
}

/// What the development server says of a nonce's held requests.
fn hold_state(nonce: &str) -> Result<desen_core::base::json::Json, String> {
    let (status, body) = control("GET", &format!("/__test/state/{nonce}"))?;
    if status != 200 {
        return Err(format!("the held requests' state answered {status}"));
    }
    desen_core::base::json::parse(&body).map_err(|e| format!("the held requests' state: {e:?}"))
}

/// One count of a slot's held requests.
fn slot_count(state: &desen_core::base::json::Json, slot: &str, key: &str) -> u64 {
    match state.get(slot).and_then(|s| s.get(key)) {
        Some(desen_core::base::json::Json::Number(n)) => *n as u64,
        _ => 0,
    }
}

/// A request for a refusal check, to the smoke's own server.
fn close_request(id: u64) -> Result<HttpRequest, String> {
    Ok(HttpRequest {
        id,
        method: HttpMethod::Get,
        url: std::env::var("DESEN_SMOKE_HTTP").map_err(|_| "DESEN_SMOKE_HTTP is not set")?,
        headers: Vec::new(),
        body: None,
        credentials: Vec::new(),
        cookies: false,
        stream: None,
        timeout: 10_000,
    })
}

/// A view's close ends what it owns there and then, while the view itself
/// is still held (as UIKit may hold a closed view). Both probes run the
/// general close fixture.
/// - The HTTP probe's own read and its release lookup go to the smoke's
///   development server, which holds them (`dev.py --test-holds`, a nonce
///   armed for this run). Once the server says both arrived and are held,
///   and the probe's own clients have both started, waiting, their tasks
///   running and nothing received, with its engine there and its display
///   link running, it closes. Its engine is closing, its link and timer
///   are gone, neither client holds a task or a reply, and both refuse a
///   new request and a download. Then the server releases both: its two
///   handlers end (a write that succeeded only says the bytes left the
///   server), Foundation releases each client's delegate (the closed
///   sessions' lifetime ended), and nothing was delivered. Whether the
///   server saw the client go away is reported, not required.
/// - The text probe takes the focus by a touch, then shows the core's
///   edit menu by a long press; the Select All action UIKit was given is
///   kept. Its close ends the text session (no ticket, the earlier one not
///   redeemed, not the first responder) and the menu's link forgets the
///   view; the kept action, run while the closed view is still held,
///   reaches nothing.
///
/// A precondition that does not hold fails the step; it is never skipped.
/// On any failure the run's held requests are released and forgotten.
fn close_resources(smoke: &Smoke) -> Result<bool, String> {
    let result = close_resources_stage(smoke);
    if result.is_err()
        && let Some(nonce) = smoke.close.borrow_mut().nonce.take()
    {
        let _ = control("POST", &format!("/__test/cleanup/{nonce}"));
    }
    result
}

fn close_resources_stage(smoke: &Smoke) -> Result<bool, String> {
    let stage = smoke.stage.get();
    let mut run = smoke.close.borrow_mut();
    let next = |stage: u32| {
        smoke.stage.set(stage);
        Ok(false)
    };
    let refused = |result: Result<(), desen_shell_apple::platform::objc::Error>| {
        matches!(result, Err(desen_shell_apple::platform::objc::Error::Closed(_)))
    };
    match stage {
        // A nonce of this run armed with two slots, then the HTTP probe,
        // whose read and release lookup go to them.
        0 => {
            // The runner made this run's nonce and releases it however the
            // run ends; the app only arms and uses it.
            let nonce = std::env::var("DESEN_SMOKE_HOLD_NONCE")
                .ok()
                .filter(|n| n.len() == 32 && n.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or("precondition not met: the runner gave no DESEN_SMOKE_HOLD_NONCE")?;
            let (status, _) = control("POST", &format!("/__test/arm/{nonce}?slots=read,lookup"))?;
            if status != 204 {
                return Err(format!(
                    "precondition not met: the development server armed no held requests ({status}); it runs with --test-holds"
                ));
            }
            run.nonce = Some(nonce.clone());
            let origin = smoke_origin()?;
            let api = format!("{origin}/__test/hold/{nonce}/read");
            let registry = format!("{origin}/__test/hold/{nonce}/lookup/");
            run.probe = Some(live_probe(smoke, "http", &api, Some(&registry))?);
            run.polls = 0;
            next(1)
        }
        // Both held by the server and both waited for by the probe: close.
        1 => {
            let nonce = run.nonce.clone().ok_or("no nonce")?;
            let held = hold_state(&nonce)?;
            let both = ["read", "lookup"]
                .iter()
                .all(|slot| slot_count(&held, slot, "arrived") == 1 && slot_count(&held, slot, "held") == 1);
            if !both {
                run.polls += 1;
                *smoke.waiting.borrow_mut() = format!("the server to hold both requests: {}", held.to_text());
                return if run.polls > 100 {
                    Err(format!(
                        "precondition not met: the server never held both requests: {}",
                        held.to_text()
                    ))
                } else {
                    Ok(false)
                };
            }
            let (probe, window) = run.probe.take().ok_or("no HTTP probe")?;
            let state = state_of(probe.as_object()).ok_or("no probe state")?;
            let (http, updates) = state.clients();
            let flying = |client: &RefCell<HttpClient>| {
                client
                    .borrow()
                    .started()
                    .iter()
                    .filter(|s| s.active && s.state == 0 && s.received == 0)
                    .count()
            };
            let (own, lookups) = (flying(http), flying(updates.client()));
            // What Foundation holds at this point, said either way: each
            // started request, whether it is still waited for, its task's
            // state and the bytes it received.
            let snapshot = format!(
                "its client {:?}, its release check {:?}",
                http.borrow().started(),
                updates.client().borrow().started()
            );
            let before = [
                ("its display link runs", state.frames_running().0),
                ("its engine is there", state.driver.has_engine()),
                ("its own read is started and waited for", own > 0),
                ("its release lookup is started and waited for", lookups > 0),
            ];
            if let Some((what, _)) = before.iter().find(|(_, holds)| !holds) {
                return Err(format!("precondition not met: {what}; at the check: {snapshot}"));
            }
            for (name, client) in [("its client", http), ("its release check", updates.client())] {
                let delegate = client.borrow().delegate().ok_or("a client has no delegate")?;
                run.marks.push((name, WeakMark::new(delegate)));
            }
            probe.close();
            let closed = |client: &RefCell<HttpClient>| {
                let c = client.borrow();
                c.started().is_empty() && !c.pending()
            };
            // Each call ends its borrow at its own semicolon.
            let http_closed = closed(http);
            let updates_closed = closed(updates.client());
            let http_send = refused(http.borrow_mut().send(close_request(9100)?));
            let updates_send = refused(updates.client().borrow_mut().send(close_request(9101)?));
            let http_download =
                refused(http.borrow_mut().download(9102, "https://desen.run/install.sh".into()));
            let updates_download =
                refused(updates.client().borrow_mut().download(9103, "https://desen.run/install.sh".into()));
            let after = [
                ("its engine is closing", state.driver.is_closing() && !state.driver.has_engine()),
                ("its link and timer are gone", state.frames_running() == (false, false)),
                ("the HTTP client was closed", http_closed),
                ("the release check was closed", updates_closed),
                ("a new request of the HTTP client is refused", http_send),
                ("a new request of the release check is refused", updates_send),
                ("a download of the HTTP client is refused", http_download),
                ("a download of the release check is refused", updates_download),
            ];
            if let Some((what, _)) = after.iter().find(|(_, holds)| !holds) {
                return Err(format!("after the close: not {what}"));
            }
            hide(&window);
            run.probe = Some((probe, window));
            key_again(smoke)?;
            run.results.push(format!(
                "HTTP probe: the server held its read and its release lookup, and its clients had {own} read(s) and {lookups} lookup(s) started and waited for, tasks running, nothing received ({snapshot}); then closing engine, no link or timer, both clients closed, new requests and downloads refused"
            ));
            run.polls = 0;
            next(2)
        }
        // Only now does the server let go of the two requests.
        2 => {
            let nonce = run.nonce.clone().ok_or("no nonce")?;
            let (status, _) = control("POST", &format!("/__test/release/{nonce}"))?;
            if status != 204 {
                return Err(format!("the server did not release the held requests ({status})"));
            }
            run.polls = 0;
            next(3)
        }
        // The server's handlers ended and Foundation released each closed
        // session's delegate; nothing was delivered.
        3 => {
            let nonce = run.nonce.clone().ok_or("no nonce")?;
            let held = hold_state(&nonce)?;
            let done = ["read", "lookup"].iter().all(|slot| slot_count(&held, slot, "done") == 1);
            let freed = run.marks.iter().all(|(_, mark)| mark.freed());
            if !(done && freed) {
                run.polls += 1;
                *smoke.waiting.borrow_mut() = format!(
                    "the server's handlers to end and the closed sessions' delegates to go: {}",
                    held.to_text()
                );
                return if run.polls > 100 {
                    Err(format!(
                        "after the release: handlers ended {done}, delegates released {freed}: {}",
                        held.to_text()
                    ))
                } else {
                    Ok(false)
                };
            }
            // Each held request ended by the release, not by the server's bound.
            for slot in ["read", "lookup"] {
                let results = match held.get(slot).and_then(|s| s.get("results")) {
                    Some(desen_core::base::json::Json::Array(results)) => results.clone(),
                    _ => Vec::new(),
                };
                let released = matches!(results.as_slice(), [desen_core::base::json::Json::String(r)] if r.starts_with("204 "));
                if !released {
                    return Err(format!(
                        "the held {slot} request did not end by the release: {}",
                        held.to_text()
                    ));
                }
            }
            let (probe, _) = run.probe.take().ok_or("no closed probe")?;
            let state = state_of(probe.as_object()).ok_or("no probe state")?;
            let (http, updates) = state.clients();
            let nothing = |client: &RefCell<HttpClient>| {
                let mut c = client.borrow_mut();
                c.take().is_empty() && c.take_downloads().is_empty()
            };
            if !(nothing(http) && nothing(updates.client())) {
                return Err("a closed client delivered a reply after its session ended".into());
            }
            let server = ["read", "lookup"]
                .iter()
                .map(|slot| {
                    let results =
                        held.get(slot).and_then(|s| s.get("results")).map_or("[]".into(), |r| r.to_text());
                    format!("{slot}: client gone seen {}, results {results}", slot_count(&held, slot, "gone"))
                })
                .collect::<Vec<_>>()
                .join(", ");
            run.results.push(format!(
                "the server released both and its handlers ended ({server}); Foundation released both delegates (the closed sessions ended); nothing delivered"
            ));
            // The nonce is let go only once the server says it is cleaned up;
            // the runner keeps it as the last backup either way.
            match control("POST", &format!("/__test/cleanup/{nonce}"))? {
                (204 | 404, _) => run.nonce = None,
                (status, _) => return Err(format!("the held requests' cleanup answered {status}")),
            }
            report(&format!("smoke: close-resources: {}", run.results.join("; ")));
            run.results.clear();
            next(4)
        }
        // The text probe launches; once its first read is answered and it
        // drew a few frames, it takes the focus by a touch on its field.
        4 => {
            let (probe, window) = live_probe(smoke, "text", &smoke_origin()?, None)?;
            run.probe = Some((probe, window));
            run.polls = 0;
            next(5)
        }
        5 => {
            let view = run.probe.as_ref().ok_or("no text probe")?.0.as_object();
            let state = state_of(view).ok_or("no probe state")?;
            run.polls += 1;
            if state.clients().0.borrow().pending() || run.polls < 10 {
                *smoke.waiting.borrow_mut() = "the text probe's first read to be answered".into();
                if run.polls <= 200 {
                    return Ok(false);
                }
                let started = state.clients().0.borrow().started();
                return Err(format!(
                    "precondition not met: the text probe's first read was never answered: started {started:?}, frames {:?}, engine {}",
                    state.frames_running(),
                    state.driver.has_engine()
                ));
            }
            touch_view(view, PointerPhase::Down, CLOSE_FIELD);
            touch_view(view, PointerPhase::Up, CLOSE_FIELD);
            run.polls = 0;
            next(6)
        }
        // Focused: a long press asks for the core's edit menu.
        6 => {
            let view = run.probe.as_ref().ok_or("no text probe")?.0.as_object();
            let state = state_of(view).ok_or("no probe state")?;
            let ticket = state.text.try_borrow().ok().and_then(|t| t.ticket());
            let (Some(ticket), true) = (ticket, first_responder(view)) else {
                run.polls += 1;
                *smoke.waiting.borrow_mut() =
                    "the text probe's focus: a ticket and the first responder".into();
                return if run.polls > 100 {
                    Err("precondition not met: the text probe took no focus".into())
                } else {
                    Ok(false)
                };
            };
            run.ticket = Some(ticket);
            run.presented = seen_of(view).map_or(0, |s| s.presented);
            touch_view(view, PointerPhase::Down, CLOSE_FIELD);
            run.polls = 0;
            next(7)
        }
        7 => {
            let view = run.probe.as_ref().ok_or("no text probe")?.0.as_object();
            let state = state_of(view).ok_or("no probe state")?;
            let seen = seen_of(view).ok_or("no probe state")?;
            if seen.presented == run.presented {
                run.polls += 1;
                *smoke.waiting.borrow_mut() = "UIKit's edit menu on the text probe".into();
                return if run.polls > 100 {
                    Err("precondition not met: the text probe showed no edit menu".into())
                } else {
                    Ok(false)
                };
            }
            touch_view(view, PointerPhase::Up, CLOSE_FIELD);
            let kept = given_items(view, seen.last)?
                .into_iter()
                .find(|(t, _)| t == "Select All")
                .map(|(_, a)| a)
                .ok_or("precondition not met: no Select All in the menu UIKit was given")?;
            let (link, _) = super::menu::parts_of(state).ok_or("no menu bridge")?;
            // SAFETY: the probe keeps its link alive until its close.
            let link = unsafe { Id::retain(link) }.ok_or("no link")?;
            let ticket = run.ticket.ok_or("no ticket")?;
            if !state.driver.has_engine() || !state.frames_running().0 {
                return Err("precondition not met: the text probe's engine or display link".into());
            }
            run.probe.as_ref().ok_or("no text probe")?.0.close();
            // What the input system may still call on the held closed view
            // changes nothing: a terminal refusal, not a real input method.
            let late = NSString::new("late").map_err(|e| e.to_string())?;
            // SAFETY: the held view answers UITextInput: `-insertText:` and
            // `-setMarkedText:selectedRange:` take an NSString (and an
            // NSRange); `-deleteBackward` and `-unmarkText` take nothing.
            unsafe {
                send::<_, ()>(view, sel!(c"insertText:"), (late.as_object(),));
                send::<_, ()>(
                    view,
                    sel!(c"setMarkedText:selectedRange:"),
                    (late.as_object(), NSRange { location: 0, length: 0 }),
                );
                send::<_, ()>(view, sel!(c"deleteBackward"), ());
                send::<_, ()>(view, sel!(c"unmarkText"), ());
            }
            let text = state.text.try_borrow().map_err(|_| "busy")?;
            let mut after = vec![
                ("the text session ended", text.ticket().is_none() && text.session().is_none()),
                ("the earlier ticket is refused", !text.redeems(ticket)),
                ("the closed document stays empty after late input calls", text.len16() == 0),
                ("nothing is marked after late input calls", text.marked_range().is_none()),
                ("the view let the focus go", !first_responder(view)),
                ("the view takes the focus no more", !can_focus(view)),
                ("the menu's link forgot the view", !super::menu::link_has_view(link.as_ptr())),
            ];
            drop(text);
            let (probe_before, main_before) = (
                seen_of(view).ok_or("no probe state")?,
                seen_of(smoke.view.as_object()).ok_or("no view state")?,
            );
            perform(&kept);
            let (probe_after, main_after) = (
                seen_of(view).ok_or("no probe state")?,
                seen_of(smoke.view.as_object()).ok_or("no view state")?,
            );
            after.push((
                "the kept action reached nothing",
                (probe_after.accepted, probe_after.refused, main_after.accepted, main_after.refused)
                    == (
                        probe_before.accepted,
                        probe_before.refused,
                        main_before.accepted,
                        main_before.refused,
                    ),
            ));
            if let Some((what, _)) = after.iter().find(|(_, holds)| !holds) {
                return Err(format!("after the close: not {what}"));
            }
            drop(kept);
            drop(link);
            let (probe, window) = run.probe.take().ok_or("no text probe")?;
            hide(&window);
            drop(window);
            drop(probe);
            key_again(smoke)?;
            report(
                "smoke: close-resources: text probe: focused with a ticket and an edit menu with Select All; then no session, the ticket refused, late insert/marked/delete/unmark calls changing nothing, the focus let go and not taken again, the link without the view, the kept action reaching nothing",
            );
            Ok(true)
        }
        _ => Err("no such stage".into()),
    }
}

/// What UIKit did with each reference probe's menu: `willPresent`,
/// `willDismiss` and the dismissal's completion, by probe.
struct ReferenceSeen {
    presented: AtomicU64,
    dismissed: AtomicU64,
    done: AtomicU64,
}

static REFERENCE: [ReferenceSeen; 6] = [const {
    ReferenceSeen { presented: AtomicU64::new(0), dismissed: AtomicU64::new(0), done: AtomicU64::new(0) }
}; 6];

static REFERENCE_CLASS: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static CGRectNull: super::objc::NSRect;
}

/// The reference's delegate class: it knows only its probe's index.
fn reference_class() -> Result<(ClassRef, isize), Error> {
    REFERENCE_CLASS
        .get_or_init(|| {
            type MenuFor = extern "C" fn(Id_, Sel, Id_, Id_, Id_) -> Id_;
            type Target = extern "C" fn(Id_, Sel, Id_, Id_) -> super::objc::NSRect;
            type Will = extern "C" fn(Id_, Sel, Id_, Id_, Id_);
            let mut builder = ClassBuilder::new(c"DesenSmokeMenuReference", ClassRef::get(c"NSObject")?)?;
            builder.add_ivar::<*mut c_void>(c"desenReferenceIndex")?;
            builder.add_protocol(c"UIEditMenuInteractionDelegate")?;
            for m in [
                method(
                    c"editMenuInteraction:menuForConfiguration:suggestedActions:",
                    reference_menu as MenuFor,
                ),
                method(c"editMenuInteraction:targetRectForConfiguration:", reference_target as Target),
                method(
                    c"editMenuInteraction:willPresentMenuForConfiguration:animator:",
                    reference_present as Will,
                ),
                method(
                    c"editMenuInteraction:willDismissMenuForConfiguration:animator:",
                    reference_dismiss as Will,
                ),
            ] {
                // SAFETY: each IMP's Rust signature is the C signature of
                // the UIEditMenuInteractionDelegate method it names.
                unsafe { builder.add_method(&m)? };
            }
            let cls = builder.register();
            Ok((cls, ivar_offset(cls, c"desenReferenceIndex")?))
        })
        .clone()
}

/// A delegate's probe index.
fn reference_index(delegate: Id_) -> Option<usize> {
    let Some(Ok((_, offset))) = REFERENCE_CLASS.get() else { return None };
    // SAFETY: `delegate` is a live instance of our class; the ivar is
    // pointer-sized and holds the index.
    let index = unsafe { delegate.cast::<u8>().offset(*offset).cast::<usize>().read() };
    (index < REFERENCE.len()).then_some(index)
}

/// One Select All action, whose block keeps the delegate and nothing of
/// the view, in a +0 menu (no pool of our own, as the shell's delegate).
extern "C" fn reference_menu(
    this: Id_,
    _cmd: Sel,
    _interaction: Id_,
    _configuration: Id_,
    _suggested: Id_,
) -> Id_ {
    let (Ok(action_cls), Ok(menu_cls), Ok(title)) =
        (ClassRef::get(c"UIAction"), ClassRef::get(c"UIMenu"), NSString::new("Select All"))
    else {
        return std::ptr::null_mut();
    };
    // SAFETY: `+actionWithTitle:image:identifier:handler:` copies the block
    // and returns +0; `+menuWithChildren:` takes an NSArray and returns +0.
    unsafe {
        let action: Id_ =
            block::with_handler(this, reference_index(this).unwrap_or(0), reference_chose, |handler| {
                send(
                    action_cls.as_object(),
                    sel!(c"actionWithTitle:image:identifier:handler:"),
                    (
                        title.as_object(),
                        std::ptr::null_mut::<Object>(),
                        std::ptr::null_mut::<Object>(),
                        handler,
                    ),
                )
            });
        let Ok(children) = super::foundation::NSArray::of(&[action]) else { return std::ptr::null_mut() };
        send(menu_cls.as_object(), sel!(c"menuWithChildren:"), (children.as_object(),))
    }
}

/// The null rectangle, as the shell's delegate gives for a menu.
extern "C" fn reference_target(
    _this: Id_,
    _cmd: Sel,
    _interaction: Id_,
    _configuration: Id_,
) -> super::objc::NSRect {
    // SAFETY: an immutable CoreGraphics constant.
    unsafe { CGRectNull }
}

extern "C" fn reference_present(
    this: Id_,
    _cmd: Sel,
    _interaction: Id_,
    _configuration: Id_,
    _animator: Id_,
) {
    if let Some(index) = reference_index(this) {
        REFERENCE[index].presented.fetch_add(1, Ordering::Relaxed);
    }
}

extern "C" fn reference_dismiss(this: Id_, _cmd: Sel, _interaction: Id_, _configuration: Id_, animator: Id_) {
    autoreleasepool(|| {
        let Some(index) = reference_index(this) else { return };
        REFERENCE[index].dismissed.fetch_add(1, Ordering::Relaxed);
        if animator.is_null() {
            return;
        }
        // SAFETY: `-addCompletion:` takes a `void (^)(void)` block and
        // copies it; the block keeps the delegate.
        unsafe {
            block::with_done(this, index, reference_done, |done| {
                send::<_, ()>(animator, sel!(c"addCompletion:"), (done,));
            });
        }
    })
}

extern "C" fn reference_done(_delegate: *mut Object, index: usize) {
    if let Some(seen) = REFERENCE.get(index) {
        seen.done.fetch_add(1, Ordering::Relaxed);
    }
}

/// The reference's action does nothing: no probe chooses it.
extern "C" fn reference_chose(_delegate: *mut Object, _index: usize, _action: *mut Object) {}

/// A toolkit reference for `menu-teardown`, for comparison only: a plain
/// UIView with its own UIEditMenuInteraction and none of Desen (no core,
/// session, driver, text input, DesenView or link), put through the same
/// probes in the same order and closed the same way. The check owns the
/// delegate (UIKit's interaction holds it weakly, the action and
/// completion blocks retain it), the interaction and the view; the delegate
/// knows only its probe's index. Each view's marker is a weak reference the
/// check owns. The step passes once every probe ran; whether a view was
/// freed is reported, never judged here.
fn menu_reference(smoke: &Smoke) -> Result<bool, String> {
    let stage = smoke.stage.get();
    let mut run = smoke.menu.borrow_mut();
    let run = &mut *run;
    let index = (stage / 10) as usize;
    let now = PROBES
        .get(index)
        .map_or("the reference's end".into(), |p| format!("toolkit {} stage {}", p.0, stage % 10));
    note_freed(run, &now);
    let Some(&(name, with_menu, dismiss_first, own_window)) = PROBES.get(index) else {
        report(&format!("smoke: menu-reference: {}", run.reference.join("; ")));
        return Ok(true);
    };
    let base = index as u32 * 10;
    let next = |stage: u32| {
        smoke.stage.set(base + stage);
        Ok(false)
    };
    let seen = &REFERENCE[index];
    match stage % 10 {
        0 => {
            let (view_cls, interaction_cls) = (
                ClassRef::get(c"UIView").map_err(|e| e.to_string())?,
                ClassRef::get(c"UIEditMenuInteraction").map_err(|e| e.to_string())?,
            );
            let (cls, offset) = reference_class().map_err(|e| e.to_string())?;
            // SAFETY: `+alloc` is +1; `-initWithFrame:`, NSObject's `-init`
            // and `-initWithDelegate:` return it; the index ivar is ours;
            // `-addInteraction:` takes the interaction. Main thread.
            let (view, delegate, interaction) = unsafe {
                let raw: Id_ = send(view_cls.as_object(), sel!(c"alloc"), ());
                let view = Id::<Object>::from_owned(send(
                    raw,
                    sel!(c"initWithFrame:"),
                    (super::objc::NSRect::new(0.0, 0.0, 200.0, 100.0),),
                ))
                .ok_or("-[UIView initWithFrame:] returned nil")?;
                let raw: Id_ = send(cls.as_object(), sel!(c"alloc"), ());
                let delegate = Id::<Object>::from_owned(send(raw, sel!(c"init"), ()))
                    .ok_or("the reference delegate is nil")?;
                delegate.as_ptr().cast::<u8>().offset(offset).cast::<usize>().write(index);
                let raw: Id_ = send(interaction_cls.as_object(), sel!(c"alloc"), ());
                let interaction =
                    Id::<Object>::from_owned(send(raw, sel!(c"initWithDelegate:"), (delegate.as_ptr(),)))
                        .ok_or("-[UIEditMenuInteraction initWithDelegate:] returned nil")?;
                send::<_, ()>(view.as_ptr(), sel!(c"addInteraction:"), (interaction.as_ptr(),));
                (view, delegate, interaction)
            };
            if own_window {
                run.probe_window = Some(window_for(smoke, view.as_ptr())?);
            } else {
                // SAFETY: both views are live; `-addSubview:` retains it.
                unsafe { send::<_, ()>(smoke.view.as_object(), sel!(c"addSubview:"), (view.as_ptr(),)) };
            }
            run.probe_interaction = interaction.as_ptr() as usize;
            run.markers.push((format!("toolkit {name}"), Marker::Weak(WeakMark::new(view.as_ptr()))));
            run.seen_freed.push(None);
            run.facts = vec![format!("first responder before the menu {}", first_responder(view.as_ptr()))];
            if with_menu {
                let number = ClassRef::get(c"NSNumber").map_err(|e| e.to_string())?;
                let configuration = ClassRef::get(c"UIEditMenuConfiguration").map_err(|e| e.to_string())?;
                // SAFETY: as the shell's `menu::apply`: an NSNumber
                // identifier, the source point, then present.
                unsafe {
                    let id: Id_ =
                        send(number.as_object(), sel!(c"numberWithUnsignedLongLong:"), (index as u64 + 1,));
                    let config: Id_ = send(
                        configuration.as_object(),
                        sel!(c"configurationWithIdentifier:sourcePoint:"),
                        (id, super::objc::NSPoint { x: 20.0, y: 20.0 }),
                    );
                    send::<_, ()>(
                        interaction.as_ptr(),
                        sel!(c"presentEditMenuWithConfiguration:"),
                        (config,),
                    );
                }
            }
            run.ref_view = Some(view);
            run.ref_delegate = Some(delegate);
            run.ref_interaction = Some(interaction);
            run.polls = 0;
            next(1)
        }
        // The menu is presented; UIKit dismisses it first if asked.
        1 => {
            if with_menu {
                if seen.presented.load(Ordering::Relaxed) == 0 {
                    run.polls += 1;
                    *smoke.waiting.borrow_mut() = format!("UIKit's willPresent for toolkit {name}");
                    return if run.polls > 100 {
                        Err(format!("toolkit {name}: UIKit presented no menu"))
                    } else {
                        Ok(false)
                    };
                }
                if dismiss_first {
                    let interaction = run.ref_interaction.as_ref().ok_or("no reference interaction")?;
                    // SAFETY: `-dismissMenu` dismisses the presented menu.
                    unsafe { send::<_, ()>(interaction.as_ptr(), sel!(c"dismissMenu"), ()) };
                }
            }
            run.polls = 0;
            next(2)
        }
        // After the dismissal completed, when asked: the same close as the
        // shell's (`menu::close`), then the same release as the teardown's.
        2 => {
            if with_menu && dismiss_first && seen.done.load(Ordering::Relaxed) == 0 {
                run.polls += 1;
                *smoke.waiting.borrow_mut() = format!("the dismissal's completion for toolkit {name}");
                return if run.polls > 100 {
                    Err(format!("toolkit {name}: the dismissal never completed"))
                } else {
                    Ok(false)
                };
            }
            let view = run.ref_view.take().ok_or("no reference view")?;
            let interaction = run.ref_interaction.take().ok_or("no reference interaction")?;
            run.facts.push(format!("before the close {}", first_responder(view.as_ptr())));
            // SAFETY: both are live; `-dismissMenu` acts only if a menu is
            // presented; `-removeInteraction:` takes the interaction.
            unsafe {
                send::<_, ()>(interaction.as_ptr(), sel!(c"dismissMenu"), ());
                send::<_, ()>(view.as_ptr(), sel!(c"removeInteraction:"), (interaction.as_ptr(),));
            }
            drop(interaction);
            run.ref_delegate = None;
            run.facts.push(format!("after the close {}", first_responder(view.as_ptr())));
            let left = !has_interaction(view.as_ptr(), run.probe_interaction);
            run.facts.push(format!("the interaction left the view {left}"));
            match run.probe_window.take() {
                Some((window, controller)) => {
                    // SAFETY: the window is live; `-setHidden:` takes BOOL.
                    unsafe { send::<_, ()>(window.as_ptr(), sel!(c"setHidden:"), (super::ffi::YES,)) };
                    drop(window);
                    drop(controller);
                    drop(view);
                    // SAFETY: as in the teardown: the smoke's window is key again.
                    let key = unsafe {
                        let main: Id_ = send(smoke.view.as_object(), sel!(c"window"), ());
                        send::<_, ()>(main, sel!(c"makeKeyWindow"), ());
                        bool_of(send::<_, BOOL>(main, sel!(c"isKeyWindow"), ()))
                    };
                    if !key {
                        return Err(format!("toolkit {name}: the smoke's window is not key again"));
                    }
                    run.facts.push("the smoke's window key again".into());
                }
                None => {
                    // SAFETY: the view is live; `-removeFromSuperview`
                    // releases the parent's retain; dropping it ours.
                    unsafe { send::<_, ()>(view.as_ptr(), sel!(c"removeFromSuperview"), ()) };
                    drop(view);
                }
            }
            run.polls = 0;
            next(3)
        }
        // Its own marker, in the same wait as the teardown's.
        _ => {
            let freed = run.markers.last().is_some_and(|(_, marker)| marker.freed());
            if !freed && run.polls < 100 {
                run.polls += 1;
                return Ok(false);
            }
            let counts = format!(
                "presented {}, dismissal started {}, completed {}",
                seen.presented.load(Ordering::Relaxed),
                seen.dismissed.load(Ordering::Relaxed),
                seen.done.load(Ordering::Relaxed)
            );
            let facts = run.facts.join(", ");
            let result = if freed { "freed" } else { "not freed in its own wait" };
            run.reference.push(format!("toolkit {name}: {facts}, {counts}; {result}"));
            next(10)
        }
    }
}

/// A probe whose native view outlived the check's own wait: its link and
/// kept action, to check again once its state is seen freed.
struct Later {
    name: &'static str,
    marker: usize,
    link: Id<Object>,
    kept: Option<Id<Object>>,
    done: bool,
}

/// Views of the check's own, closed while the check still holds them:
/// each one's menu model ended, its link forgot it, its state owns no
/// menu bridge, its interaction was removed and it let the focus go; a
/// kept action of its menu reaches neither it nor the smoke's view. Then
/// the check lets go of it. A view that showed no menu is freed within the
/// wait; a view that showed one may be kept by UIKit after that (09 §5.10
/// item 4 asks nothing of its native lifetime), which is reported: when
/// its state is seen freed later, its link and kept action are checked
/// again, without touching the view.
fn menu_teardown(smoke: &Smoke) -> Result<bool, String> {
    let stage = smoke.stage.get();
    let mut run = smoke.menu.borrow_mut();
    let probe_index = (stage / 10) as usize;
    let run = &mut *run;
    let now = PROBES
        .get(probe_index)
        .map_or("the teardown's end".into(), |p| format!("{} stage {}", p.0, stage % 10));
    note_freed(run, &now);
    check_later(smoke, run, &now)?;
    let Some(&(name, with_menu, dismiss_first, own_window)) = PROBES.get(probe_index) else {
        report(&format!("smoke: menu-teardown: {}", run.teardown.join("; ")));
        let at_end: Vec<String> = run
            .markers
            .iter()
            .zip(&run.seen_freed)
            .map(|((n, _), seen)| format!("{n}: {}", seen.as_deref().unwrap_or("not freed")))
            .collect();
        report(&format!("smoke: menu-teardown: first seen freed at: {}", at_end.join("; ")));
        if !run.later_results.is_empty() {
            report(&format!("smoke: menu-teardown: freed later: {}", run.later_results.join("; ")));
        }
        return Ok(true);
    };
    let base = probe_index as u32 * 10;
    let next = |stage: u32| {
        smoke.stage.set(base + stage);
        Ok(false)
    };
    match stage % 10 {
        0 => {
            let (probe, window) = probe_view(smoke, own_window)?;
            run.probe_window = window;
            let state = state_of(probe.as_object()).ok_or("no probe state")?;
            let (link, interaction) = super::menu::parts_of(state).ok_or("no probe bridge")?;
            // SAFETY: the probe keeps its link alive.
            run.probe_link = unsafe { Id::retain(link) };
            run.probe_interaction = interaction as usize;
            let marker = state.menu_seen.freed.watch();
            run.markers.push((name.to_string(), Marker::State(marker.clone())));
            run.seen_freed.push(None);
            run.marker = Some(marker);
            if with_menu {
                if let Ok(mut menu) = state.menu.try_borrow_mut() {
                    menu.request(
                        EditMenuKind::Menu,
                        Point { x: 20.0, y: 20.0 },
                        desen_frame::Rect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 },
                        vec![EditCommand::SelectAll],
                        // A fixture token, no core's: the kept action is tried
                        // after the close.
                        0,
                    );
                }
                super::menu::apply(state);
            }
            run.probe = Some(probe);
            run.polls = 0;
            next(1)
        }
        // The menu is presented: keep its action; dismiss it first if asked.
        1 => {
            let probe = run.probe.as_ref().ok_or("no probe")?.as_object();
            if with_menu {
                let seen = seen_of(probe).ok_or("no probe state")?;
                if seen.presented == 0 {
                    run.polls += 1;
                    return if run.polls > 100 {
                        Err(format!("{name}: UIKit presented no menu"))
                    } else {
                        Ok(false)
                    };
                }
                run.kept = Some(
                    given_items(probe, seen.last)?
                        .into_iter()
                        .find(|(t, _)| t == "Select All")
                        .map(|(_, a)| a)
                        .ok_or("no Select All")?,
                );
                run.generation = seen.last;
                if dismiss_first {
                    let state = state_of(probe).ok_or("no probe state")?;
                    let (_, interaction) = super::menu::parts_of(state).ok_or("no probe bridge")?;
                    // SAFETY: `-dismissMenu` dismisses the presented menu.
                    unsafe { send::<_, ()>(interaction, sel!(c"dismissMenu"), ()) };
                }
            }
            run.polls = 0;
            next(2)
        }
        // After UIKit's dismissal completed, when asked: the close, checked
        // while the check holds the view, then let go of.
        2 => {
            let probe = run.probe.as_ref().ok_or("no probe")?.as_object();
            if with_menu && dismiss_first {
                let state = state_of(probe).ok_or("no probe state")?;
                if state.menu.try_borrow().is_ok_and(|m| m.accept(run.generation)) {
                    run.polls += 1;
                    return if run.polls > 100 {
                        Err(format!("{name}: the dismissal never completed"))
                    } else {
                        Ok(false)
                    };
                }
            }
            let probe = run.probe.take().ok_or("no probe")?;
            let view = probe.as_object();
            let state = state_of(view).ok_or("no probe state")?;
            let link = run.probe_link.clone().ok_or("no probe link")?;
            probe.close();
            let ended = state.menu.try_borrow().is_ok_and(|m| m.ended() && !m.accept(run.generation));
            let held = [
                ("its menu model ended", ended),
                ("its link forgot it", !super::menu::link_has_view(link.as_ptr())),
                ("its state owns no menu bridge", super::menu::parts_of(state).is_none()),
                ("its interaction was removed", !has_interaction(view, run.probe_interaction)),
                ("it let the focus go", !first_responder(view)),
            ];
            if let Some((what, _)) = held.iter().find(|(_, holds)| !holds) {
                return Err(format!("{name}: closed and held, but not {what}"));
            }
            if let Some(old) = run.kept.as_ref() {
                let before = (
                    seen_of(view).ok_or("no probe state")?,
                    seen_of(smoke.view.as_object()).ok_or("no view state")?,
                );
                perform(old);
                let after = (
                    seen_of(view).ok_or("no probe state")?,
                    seen_of(smoke.view.as_object()).ok_or("no view state")?,
                );
                let counts = |(p, m): &(Seen, Seen)| (p.accepted, p.refused, m.accepted, m.refused);
                if counts(&before) != counts(&after) {
                    return Err(format!(
                        "{name}: closed and held, its kept action reached it or the smoke's view"
                    ));
                }
            }
            // The check lets go of the view: as the shell's scene ends, the
            // window hides, then the window, its controller and the view
            // are released; or the view leaves the smoke's view.
            match run.probe_window.take() {
                Some((window, controller)) => {
                    // SAFETY: the window is live; `-setHidden:` takes BOOL.
                    unsafe { send::<_, ()>(window.as_ptr(), sel!(c"setHidden:"), (super::ffi::YES,)) };
                    drop(window);
                    drop(controller);
                    drop(probe);
                    key_again(smoke).map_err(|e| format!("{name}: {e}"))?;
                }
                None => {
                    // SAFETY: the probe is live; `-removeFromSuperview` releases
                    // the parent's retain; dropping `probe` releases ours.
                    unsafe { send::<_, ()>(view, sel!(c"removeFromSuperview"), ()) };
                    drop(probe);
                }
            }
            run.polls = 0;
            next(3)
        }
        // The native view: freed within the wait, or still kept by UIKit.
        _ => {
            let freed = run.marker.as_ref().is_some_and(|m| m.get());
            if !freed && run.polls < 100 {
                run.polls += 1;
                return Ok(false);
            }
            if !freed && !with_menu {
                return Err(format!("{name}: a view that showed no menu was not freed within the wait"));
            }
            let link = run.probe_link.take().ok_or("no probe link")?;
            let kept = run.kept.take();
            let closed = if with_menu {
                "closed and held: model ended, link without the view, no bridge, interaction removed, focus let go, the kept action inert on it and on the smoke's view"
            } else {
                "closed and held: model ended, link without the view, no bridge, interaction removed, focus let go"
            };
            let native = if freed {
                isolated(smoke, &link, kept.as_ref()).map_err(|e| format!("{name}: freed, but {e}"))?;
                "released by the check; freed within the wait, its link and kept action checked again"
            } else {
                let marker = run.markers.len() - 1;
                run.later.push(Later { name, marker, link, kept, done: false });
                "released by the check; the native view is still kept after the wait"
            };
            run.teardown.push(format!("{name}: {closed}; {native}"));
            next(10)
        }
    }
}

/// After a view's state was freed: its link points at nothing, and its
/// kept action leaves the smoke's view as it was. The view is not touched.
fn isolated(smoke: &Smoke, link: &Id<Object>, kept: Option<&Id<Object>>) -> Result<(), String> {
    if super::menu::link_has_view(link.as_ptr()) {
        return Err("its link points at it".into());
    }
    if let Some(old) = kept {
        let before = seen_of(smoke.view.as_object()).ok_or("no view state")?;
        perform(old);
        let after = seen_of(smoke.view.as_object()).ok_or("no view state")?;
        if (after.accepted, after.refused) != (before.accepted, before.refused) {
            return Err("its kept action reached the smoke's view".into());
        }
    }
    Ok(())
}

/// Each view that outlived its wait and whose state is now seen freed:
/// its link and kept action are checked again.
fn check_later(smoke: &Smoke, run: &mut MenuRun, now: &str) -> Result<(), String> {
    for later in run.later.iter_mut().filter(|l| !l.done) {
        if !run.markers.get(later.marker).is_some_and(|(_, m)| m.freed()) {
            continue;
        }
        later.done = true;
        isolated(smoke, &later.link, later.kept.as_ref())
            .map_err(|e| format!("{}: freed later, but {e}", later.name))?;
        run.later_results.push(format!("{} at {now}: its link and kept action checked again", later.name));
    }
    Ok(())
}
