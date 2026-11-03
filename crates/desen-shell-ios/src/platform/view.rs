//! `DesenView`: the root view controller's view, a `UIView` subclass
//! defined at run time. It owns the session through one ivar (the shared
//! [`Driver`]), shows the frames in its own layer, turns UIKit's touches
//! into pointer inputs, ticks from a display link and a timer, and reads
//! the environment from its trait collection, its window and the system.
//!
//! Reentrancy: UIKit may call back into the view while the view is inside
//! a call into UIKit. No borrow of the session is held across an
//! Objective-C send; a message that finds the session borrowed waits in
//! the driver's queue.

mod outgoing;

mod semantics;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{CStr, c_void};
use std::sync::OnceLock;

use desen_frame::{DataErrorKind, DataPart, DataReply, InputKind, Point, ReplyValue};
use desen_shell::host::ShellRequest;
use desen_shell_apple::platform::frames::Frames;
use desen_shell_apple::platform::http::{HttpClient, close_cell};
use desen_shell_apple::platform::release::Updates;
use desen_shell_apple::platform::system::fresh_seed;
use desen_shell_apple::platform::url;
use desen_shell_apple::text_input::TextInputClient;
use desen_shell_native::clock::Clock;
use desen_shell_native::driver::{Driver, Pending};
use desen_shell_native::environment::Readings;
use desen_shell_native::session::Session;

use super::ffi::{self, BOOL, NO, Object, YES};
use super::foundation::{NSArray, NSString, current_locale, time_zone_name};
use super::objc::{
    ClassBuilder, ClassRef, Error, Id, MainThread, Message, Method, NSPoint, NSRect, Sel, UIEdgeInsets,
    autoreleasepool, bool_of, ivar_offset, method, nil, object_type, sel, send, send_super,
};
use super::{quartz, text};
use crate::edit_menu::EditMenu;
use crate::keyboard::Traits;
use crate::readings::{self, ViewGeometry};
use crate::runtime::{report, report_diagnostics};
use crate::touches::{self, Phase, TouchFields, TouchTracker};

object_type!(DesenView);

const STATE_IVAR: &CStr = c"desenState";

type Id_ = *mut Object;

/// The Rust side of one view.
pub struct ViewState {
    semantics: RefCell<desen_shell_apple::platform::semantics::Consumer>,
    /// The session, its clock and what waits for it.
    pub(super) driver: Driver,
    /// The display link, the timer and the buffers the layer shows.
    frames: Frames,
    touches: RefCell<TouchTracker>,
    outgoing_drag: RefCell<outgoing::Outgoing>,
    drag_bridge: RefCell<Option<Id<Object>>>,
    http: RefCell<HttpClient>,
    pub(super) files: RefCell<desen_shell_native::files::Files>,
    pub(super) external_drop: RefCell<super::drop::State>,
    drop_interaction: RefCell<Option<Id<Object>>>,
    media: RefCell<Option<desen_shell_apple::platform::media::MediaClient>>,
    media_frames: RefCell<BTreeMap<u64, desen_shell_apple::platform::media::VideoFrame>>,
    /// The release check's own requests (09 §7.4).
    updates: Updates,
    /// What the on-screen keyboard covers of the view's bottom, in points.
    keyboard_overlap: Cell<f64>,
    /// The scene is active: its window takes input.
    active: Cell<bool>,
    /// The scene is in the background (09 §4.5 item 5).
    background: Cell<bool>,
    /// The view's own layer, retained here as well as by the view.
    layer: Option<Id<Object>>,
    /// The focused text input's document for the input system.
    pub(super) text: RefCell<TextInputClient>,
    /// UIKit's input delegate, not retained (UIKit clears it first).
    pub(super) input_delegate: Cell<Id_>,
    /// The tokenizer the input system asks for, made once.
    pub(super) tokenizer: RefCell<Option<Id<Object>>>,
    /// The keyboard traits the open session asked for.
    pub(super) traits: Cell<Option<Traits>>,
    /// The core's edit menu: what UIKit shows and which actions may act.
    pub(super) menu: RefCell<EditMenu>,
    /// The edit-menu interaction and its delegate, made with the view.
    pub(super) menu_bridge: RefCell<Option<super::menu::Bridge>>,
    /// What UIKit did with the edit menu, for the development checks.
    #[cfg(feature = "native-tests")]
    pub(super) menu_seen: super::observation::MenuSeen,
    /// What UIKit delivered to this view, when observed.
    #[cfg(feature = "native-tests")]
    pub(super) observed: super::observation::Observed,
}

impl ViewState {
    /// The state of a view whose `session` was opened at a time `clock`
    /// read, so the messages that follow never go back from it.
    pub fn new(
        session: Session,
        clock: Clock,
        #[cfg(feature = "native-tests")] observed: super::observation::Observed,
    ) -> ViewState {
        let mut http = HttpClient::default();
        if let Err(error) = http.configure_cookies(session.data().root()) {
            report(&format!("native cookies unavailable: {error}"));
        }
        match desen_shell_apple::platform::credentials::Namespace::for_data_root(session.data().root()) {
            Ok(namespace) => {
                if let Err(error) = http.configure_credentials(namespace) {
                    report(&format!("native credentials unavailable: {error}"));
                }
            }
            Err(error) => report(&error.to_string()),
        }
        ViewState {
            driver: Driver::new(session, clock),
            semantics: RefCell::new(Default::default()),
            frames: Frames::new(),
            touches: RefCell::new(TouchTracker::new()),
            outgoing_drag: RefCell::new(outgoing::Outgoing::default()),
            drag_bridge: RefCell::new(None),
            http: RefCell::new(http),
            files: RefCell::new(desen_shell_native::files::Files::new()),
            external_drop: RefCell::new(super::drop::State::default()),
            drop_interaction: RefCell::new(None),
            media: RefCell::new(
                desen_shell_apple::platform::media::MediaClient::new()
                    .map_err(|error| report(&format!("native media unavailable: {error}")))
                    .ok(),
            ),
            media_frames: RefCell::new(BTreeMap::new()),
            updates: Updates::default(),
            keyboard_overlap: Cell::new(0.0),
            active: Cell::new(false),
            background: Cell::new(false),
            layer: None,
            text: RefCell::new(TextInputClient::new()),
            input_delegate: Cell::new(nil()),
            tokenizer: RefCell::new(None),
            traits: Cell::new(None),
            menu: RefCell::new(EditMenu::new()),
            menu_bridge: RefCell::new(None),
            #[cfg(feature = "native-tests")]
            menu_seen: super::observation::MenuSeen::default(),
            #[cfg(feature = "native-tests")]
            observed,
        }
    }

    /// Whether the display link and the timer are there, for the
    /// development checks.
    #[cfg(feature = "native-tests")]
    pub(super) fn frames_running(&self) -> (bool, bool) {
        self.frames.running()
    }

    /// The core's HTTP client and the release check, for the development
    /// checks.
    #[cfg(feature = "native-tests")]
    pub(super) fn clients(&self) -> (&RefCell<HttpClient>, &Updates) {
        (&self.http, &self.updates)
    }

    fn layer(&self) -> *mut Object {
        self.layer.as_ref().map_or_else(nil, Id::as_ptr)
    }

    /// Hands a message to the session behind any queued before it.
    fn deliver(&self, pending: Pending) {
        self.driver.push(pending);
        self.drain();
    }
    pub(super) fn drain(&self) {
        self.driver.drain(|_, pending, id| {
            if let (Pending::Input(InputKind::Pointer(pointer)), Some(id)) = (pending, id) {
                self.outgoing_drag.borrow_mut().input(id, pointer);
            }
            super::drop::delivered(self, pending, id);
        });
        outgoing::refresh(self);
    }
}

static CLASS: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();

/// Registers the class once per process.
pub fn view_class() -> Result<(ClassRef, isize), Error> {
    CLASS.get_or_init(register).clone()
}

fn register() -> Result<(ClassRef, isize), Error> {
    let mut builder = ClassBuilder::new(c"DesenView", ClassRef::get(c"UIView")?)?;
    builder.add_ivar::<*mut c_void>(STATE_IVAR)?;
    builder.add_protocol(c"UITextInput")?;
    builder.add_protocol(c"UIDropInteractionDelegate")?;
    builder.add_protocol(c"UIDragInteractionDelegate")?;
    for m in methods() {
        // SAFETY: each IMP's Rust signature is the C signature UIKit's
        // headers declare for that selector.
        unsafe { builder.add_method(&m)? };
    }
    let cls = builder.register();
    Ok((cls, ivar_offset(cls, STATE_IVAR)?))
}

/// The methods `DesenView` defines or overrides.
pub fn methods() -> Vec<Method> {
    type Plain = extern "C" fn(Id_, Sel);
    type Event = extern "C" fn(Id_, Sel, Id_);
    type Touches = extern "C" fn(Id_, Sel, Id_, Id_);
    let mut methods = vec![
        method(c"layoutSubviews", layout_subviews as Plain),
        method(c"safeAreaInsetsDidChange", safe_area_changed as Plain),
        method(c"canBecomeFirstResponder", can_become_first_responder as extern "C" fn(Id_, Sel) -> BOOL),
        method(
            c"dragInteraction:itemsForBeginningSession:",
            outgoing::items as extern "C" fn(Id_, Sel, Id_, Id_) -> Id_,
        ),
        method(
            c"dragInteraction:previewForLiftingItem:session:",
            outgoing::lift_preview as extern "C" fn(Id_, Sel, Id_, Id_, Id_) -> Id_,
        ),
        method(c"dragInteraction:sessionWillBegin:", outgoing::will_begin as Touches),
        method(c"dragInteraction:sessionDidMove:", outgoing::moved as Touches),
        method(
            c"dragInteraction:session:didEndWithOperation:",
            outgoing::ended as extern "C" fn(Id_, Sel, Id_, Id_, usize),
        ),
        method(c"dragInteraction:sessionDidTransferItems:", outgoing::transferred as Touches),
        method(
            c"dragInteraction:sessionAllowsMoveOperation:",
            outgoing::no_move as extern "C" fn(Id_, Sel, Id_, Id_) -> BOOL,
        ),
        method(
            c"dragInteraction:sessionIsRestrictedToDraggingApplication:",
            outgoing::external as extern "C" fn(Id_, Sel, Id_, Id_) -> BOOL,
        ),
        method(
            c"dragInteraction:prefersFullSizePreviewsForSession:",
            outgoing::full_size as extern "C" fn(Id_, Sel, Id_, Id_) -> BOOL,
        ),
        method(c"touchesBegan:withEvent:", touches_began as Touches),
        method(c"touchesMoved:withEvent:", touches_moved as Touches),
        method(c"touchesEnded:withEvent:", touches_ended as Touches),
        method(c"touchesCancelled:withEvent:", touches_cancelled as Touches),
        method(c"desenFrame:", desen_frame as Event),
        method(c"desenTimer:", desen_timer as Event),
        method(c"desenTraitsChanged", traits_changed as Plain),
        method(c"desenEnvironmentChanged:", environment_changed as Event),
        method(c"desenKeyboardFrame:", keyboard_frame as Event),
        method(c"dealloc", dealloc as Plain),
    ];
    methods.extend(text::methods());
    methods.extend(semantics::methods());
    methods.extend(super::drop::methods());
    methods
}

/// The state behind an instance. The runtime dispatches our IMPs only to
/// live instances of our class, and only `dealloc` frees the state, so the
/// reference is valid for the whole callback; all access is on the main
/// thread.
pub(super) fn state_of<'a>(this: Id_) -> Option<&'a ViewState> {
    let Some(Ok((_, offset))) = CLASS.get() else { return None };
    // SAFETY: `this` is a live instance of our class; `offset` is our
    // pointer-sized ivar.
    let slot = unsafe { this.cast::<u8>().offset(*offset).cast::<*const ViewState>() };
    // SAFETY: the slot is NULL (alloc zero-fills) or the box `new` leaked,
    // which only `dealloc` frees.
    unsafe { slot.read().as_ref() }
}

/// Allocates the real UIKit subclass before its optional Rust state is
/// installed. During this existing construction phase callbacks find no
/// state; dealloc already accepts the zero-filled state ivar.
fn allocate_view(_mt: MainThread, frame: NSRect) -> Result<(Id<DesenView>, isize), Error> {
    let (cls, offset) = view_class()?;
    // SAFETY: `+alloc` returns a +1, zero-filled instance;
    // `-[UIView initWithFrame:]` takes CGRect and returns +1 or nil.
    let ptr: Id_ = unsafe {
        let raw: Id_ = send(cls.as_object(), sel!(c"alloc"), ());
        send(raw, sel!(c"initWithFrame:"), (frame,))
    };
    // SAFETY: nil or the same +1 registered DesenView instance.
    let view = unsafe { Id::<DesenView>::from_owned(ptr.cast()) }
        .ok_or(Error::Nil("-[DesenView initWithFrame:]"))?;
    Ok((view, offset))
}

/// Actual UIKit properties observed before any Core press or native touch.
#[cfg(feature = "native-tests")]
#[derive(Debug)]
pub struct NativeDragPrecontact {
    pub enabled: bool,
    pub simultaneous: bool,
    pub attached: bool,
    pub delegate: bool,
}

/// No UIApplication, window, runtime, fake session, touch or drag callback.
/// Uses the exact allocation and interaction constructor that product `new`
/// uses; the safe pre-state construction phase needs no account/storage.
#[cfg(feature = "native-tests")]
pub fn native_drag_precontact(mt: MainThread) -> Result<NativeDragPrecontact, Error> {
    let (view, _) = allocate_view(mt, NSRect::new(0.0, 0.0, 40.0, 30.0))?;
    let interaction = outgoing::attached_interaction(view.as_object())?;
    // SAFETY: these are the actual live UIKit interaction's BOOL getters and
    // +0 UIView/delegate getters, read on the proven process main thread.
    let observed = unsafe {
        let attached: Id_ = send(interaction.as_object(), sel!(c"view"), ());
        let delegate: Id_ = send(interaction.as_object(), sel!(c"delegate"), ());
        NativeDragPrecontact {
            enabled: bool_of(send::<_, BOOL>(interaction.as_object(), sel!(c"isEnabled"), ())),
            simultaneous: bool_of(send::<_, BOOL>(
                interaction.as_object(),
                sel!(c"allowsSimultaneousRecognitionDuringLift"),
                (),
            )),
            attached: attached == view.as_object(),
            delegate: delegate == view.as_object(),
        }
    };
    // Both real native objects are released within the caller's pool. No
    // production state/driver, provider lease or user resource was created.
    Ok(observed)
}

impl DesenView {
    /// A new view with `frame` owning `state`, showing frames in its own
    /// layer.
    pub fn new(_mt: MainThread, frame: NSRect, state: ViewState) -> Result<Id<DesenView>, Error> {
        let (view, offset) = allocate_view(_mt, frame)?;
        let this = view.as_object();
        // SAFETY: `-setMultipleTouchEnabled:` takes BOOL; `-layer` returns
        // the view's +0 CALayer, retained here; the filter names are
        // immutable global strings. Until the state is written below, a
        // callback finds no state and does nothing.
        let layer = unsafe {
            send::<_, ()>(this, sel!(c"setMultipleTouchEnabled:"), (YES,));
            let layer: Id_ = send(this, sel!(c"layer"), ());
            let layer = Id::<Object>::retain(layer).ok_or(Error::Nil("-[UIView layer]"))?;
            send::<_, ()>(layer.as_ptr(), sel!(c"setMagnificationFilter:"), (ffi::kCAFilterNearest,));
            send::<_, ()>(layer.as_ptr(), sel!(c"setMinificationFilter:"), (ffi::kCAFilterNearest,));
            quartz::orient(layer.as_ptr());
            layer
        };
        // SAFETY: the view is live; main thread.
        unsafe { text::accept_paste(this)? };
        // SAFETY: the view is live and clears the link in `dealloc` before
        // its state is freed.
        let bridge = unsafe { super::menu::attach(_mt, this)? };
        // SAFETY: this is the same live, main-thread view; the delegate is weak.
        let drop_interaction = unsafe { super::drop::attach(this)? };
        let boxed = Box::into_raw(Box::new(ViewState {
            layer: Some(layer),
            menu_bridge: RefCell::new(Some(bridge)),
            drop_interaction: RefCell::new(Some(drop_interaction)),
            ..state
        }));
        // SAFETY: `offset` is the pointer-sized `desenState` ivar of our
        // class; the instance is live and nothing else has written it.
        unsafe { this.cast::<u8>().offset(offset).cast::<*mut ViewState>().write(boxed) };
        semantics::install(this)?;
        outgoing::attach(this)?;
        Ok(view)
    }

    /// Starts the display link (paused) and the timer, and follows the
    /// trait collection and the system's changes. The view launches at its
    /// first layout, when its size and safe area are real.
    pub fn attach(&self) -> Result<(), Error> {
        let this = self.as_object();
        let state = state_of(this).ok_or(Error::Nil("the view's state"))?;
        let display_link = ClassRef::get(c"CADisplayLink")?;
        // SAFETY: `+displayLinkWithTarget:selector:` takes (id, SEL) and
        // returns a +0 CADisplayLink that retains the target until
        // invalidated. Our `desenFrame:` takes one object.
        let link = unsafe {
            let link: Id_ = send(
                display_link.as_object(),
                sel!(c"displayLinkWithTarget:selector:"),
                (this, sel!(c"desenFrame:")),
            );
            Id::retain(link).ok_or(Error::Nil("+[CADisplayLink displayLinkWithTarget:selector:]"))?
        };
        // SAFETY: the link is a CADisplayLink; the view is live and its
        // `desenTimer:` takes one object.
        unsafe { state.frames.start(link, this, sel!(c"desenTimer:"))? };
        follow_traits(this)?;
        // SAFETY: the view's handlers take one object; it stops observing
        // in `dealloc`.
        unsafe { observe(this)? };
        Ok(())
    }

    /// The scene became active or stopped being so.
    pub fn set_active(&self, active: bool) {
        let this = self.as_object();
        let Some(state) = state_of(this) else { return };
        state.active.set(active);
        reread(this, state);
    }

    /// The scene went to the background or came back. Going there, every
    /// stored value is written: the system may end the app without a word.
    pub fn set_background(&self, background: bool) {
        let this = self.as_object();
        let Some(state) = state_of(this) else { return };
        state.background.set(background);
        reread(this, state);
        if background {
            state.driver.with_session(Session::flush_storage);
            report_problems(state);
        }
    }

    /// The scene is gone. The engine's close comes first, so nothing that a
    /// platform call below brings in reaches it; the engine ends now or as
    /// soon as its session is free. Then the edit menu, the text session,
    /// the display link and the timer (which let the view go) and the HTTP
    /// clients end. The state itself stays until `dealloc`.
    pub fn close(&self) {
        let Some(state) = state_of(self.as_object()) else { return };
        semantics::close(state);
        state.driver.close(|mut session| {
            session.flush_storage();
            for problem in session.take_problems() {
                report(&problem.0);
            }
        });
        // SAFETY: the view is live and `state` is its own; main thread.
        unsafe { super::menu::close(self.as_object(), state) };
        super::drop::cancel(state);
        let interaction = state.drop_interaction.borrow_mut().take();
        if let Some(interaction) = interaction {
            // SAFETY: the interaction belongs to this live view; main thread.
            unsafe {
                send::<_, ()>(self.as_object(), sel!(c"removeInteraction:"), (interaction.as_ptr(),));
            }
        }
        // SAFETY: as above.
        if !unsafe { text::closed(self.as_object(), state) } {
            report("close: the text input was busy and is not closed");
        }
        state.outgoing_drag.borrow_mut().clear();
        outgoing::refresh(state);
        state.frames.stop();
        if let Some(media) = state.media.borrow_mut().as_mut() {
            media.close_all();
        }
        state.media_frames.borrow_mut().clear();
        if !close_cell(&state.http) {
            report("close: the HTTP client was busy and is not closed");
        }
        if !state.updates.close() {
            report("close: the release check was busy and is not closed");
        }
    }
}

/// The view's readings (09 §4.5). `None` before the view is in a window.
fn read(this: Id_, state: &ViewState) -> Option<Readings> {
    // SAFETY: `this` is a live view; main thread. Each getter's C type is
    // the one sent: CGRect, UIEdgeInsets, `UITraitCollection *` (+0),
    // CGFloat, NSInteger, BOOL; `+[UIFontMetrics defaultMetrics]` is +0 and
    // `-scaledValueForValue:compatibleWithTraitCollection:` takes
    // (CGFloat, UITraitCollection *).
    unsafe {
        let window: Id_ = send(this, sel!(c"window"), ());
        if window.is_null() {
            return None;
        }
        let bounds: NSRect = send(this, sel!(c"bounds"), ());
        let insets: UIEdgeInsets = send(this, sel!(c"safeAreaInsets"), ());
        let traits: Id_ = send(this, sel!(c"traitCollection"), ());
        let density: f64 = send(traits, sel!(c"displayScale"), ());
        let style: isize = send(traits, sel!(c"userInterfaceStyle"), ());
        let contrast: isize = send(traits, sel!(c"accessibilityContrast"), ());
        let direction: isize = send(this, sel!(c"effectiveUserInterfaceLayoutDirection"), ());
        let metrics: Id_ =
            send(ClassRef::get(c"UIFontMetrics").ok()?.as_object(), sel!(c"defaultMetrics"), ());
        let text_scale: f64 =
            send(metrics, sel!(c"scaledValueForValue:compatibleWithTraitCollection:"), (1.0f64, traits));
        let geometry = ViewGeometry {
            width: bounds.size.width,
            height: bounds.size.height,
            safe_area: desen_frame::Insets {
                top: insets.top,
                right: insets.right,
                bottom: insets.bottom,
                left: insets.left,
            },
        };
        Some(Readings {
            device: device(),
            viewport: readings::viewport(geometry, state.keyboard_overlap.get()),
            density,
            color_scheme: readings::color_scheme(style),
            locale: current_locale().and_then(|codes| codes.tag()).unwrap_or_else(|| "en".into()),
            direction: readings::direction(direction),
            time_zone: time_zone_name().unwrap_or_else(|| "UTC".into()),
            text_scale,
            reduced_motion: bool_of(ffi::UIAccessibilityIsReduceMotionEnabled()),
            reduced_transparency: bool_of(ffi::UIAccessibilityIsReduceTransparencyEnabled()),
            contrast: readings::contrast(contrast),
            window_focused: state.active.get(),
            fullscreen: fills_screen(window),
            suspended: state.background.get(),
        })
    }
}

/// The device: whether this is an iPhone app on a Mac, and whether a mouse
/// or a keyboard is attached (GameController).
fn device() -> desen_shell_native::environment::Device {
    // SAFETY: `+processInfo` is +0; `-isiOSAppOnMac` returns BOOL; `+mice`
    // returns a +0 NSArray and `+coalescedKeyboard` a +0 GCKeyboard or nil.
    unsafe {
        let on_mac = ClassRef::get(c"NSProcessInfo").is_ok_and(|cls| {
            let info: Id_ = send(cls.as_object(), sel!(c"processInfo"), ());
            bool_of(send::<_, BOOL>(info, sel!(c"isiOSAppOnMac"), ()))
        });
        let mouse = ClassRef::get(c"GCMouse").is_ok_and(|cls| {
            let mice: Id_ = send(cls.as_object(), sel!(c"mice"), ());
            !mice.is_null() && send::<_, usize>(mice, sel!(c"count"), ()) > 0
        });
        let keyboard = ClassRef::get(c"GCKeyboard")
            .is_ok_and(|cls| !send::<_, Id_>(cls.as_object(), sel!(c"coalescedKeyboard"), ()).is_null());
        readings::device(on_mac, mouse, keyboard)
    }
}

/// Whether the window covers its screen: always on an iPhone, not in an
/// iPad's split view or a stage.
///
/// # Safety
/// `window` is a live UIWindow; main thread.
unsafe fn fills_screen(window: Id_) -> bool {
    // SAFETY: `-windowScene` and `-screen` return +0 objects or nil;
    // `-bounds` returns CGRect.
    unsafe {
        let scene: Id_ = send(window, sel!(c"windowScene"), ());
        if scene.is_null() {
            return false;
        }
        let screen: Id_ = send(scene, sel!(c"screen"), ());
        if screen.is_null() {
            return false;
        }
        let own: NSRect = send(window, sel!(c"bounds"), ());
        let full: NSRect = send(screen, sel!(c"bounds"), ());
        own.size == full.size
    }
}

/// Follows the traits the readings come from.
fn follow_traits(this: Id_) -> Result<(), Error> {
    let traits = [
        c"UITraitUserInterfaceStyle",
        c"UITraitDisplayScale",
        c"UITraitAccessibilityContrast",
        c"UITraitLayoutDirection",
        c"UITraitPreferredContentSizeCategory",
    ]
    .into_iter()
    .map(|name| ClassRef::get(name).map(ClassRef::as_object))
    .collect::<Result<Vec<_>, _>>()?;
    let traits = NSArray::of(&traits)?;
    // SAFETY: `-registerForTraitChanges:withTarget:action:` (iOS 17) takes
    // (NSArray<UITrait> *, id, SEL) and returns a +0 registration the view
    // keeps; our `desenTraitsChanged` takes nothing.
    unsafe {
        let _: Id_ = send(
            this,
            sel!(c"registerForTraitChanges:withTarget:action:"),
            (traits.as_object(), this, sel!(c"desenTraitsChanged")),
        );
    }
    Ok(())
}

/// Observes the notifications of what the readings come from.
///
/// # Safety
/// `this` is a live view that stops observing in `dealloc`; main thread.
unsafe fn observe(this: Id_) -> Result<(), Error> {
    let center = ClassRef::get(c"NSNotificationCenter")?;
    // SAFETY: the names are immutable global strings; `+defaultCenter` is
    // +0; `-addObserver:selector:name:object:` takes (id, SEL, NSString *,
    // id) and does not retain the observer.
    unsafe {
        let center: Id_ = send(center.as_object(), sel!(c"defaultCenter"), ());
        let changed = [
            ffi::UIAccessibilityReduceMotionStatusDidChangeNotification,
            ffi::UIAccessibilityReduceTransparencyStatusDidChangeNotification,
            ffi::UIContentSizeCategoryDidChangeNotification,
            ffi::NSCurrentLocaleDidChangeNotification,
            ffi::NSSystemTimeZoneDidChangeNotification,
            ffi::GCKeyboardDidConnectNotification,
            ffi::GCKeyboardDidDisconnectNotification,
            ffi::GCMouseDidConnectNotification,
            ffi::GCMouseDidDisconnectNotification,
        ];
        for name in changed {
            send::<_, ()>(
                center,
                sel!(c"addObserver:selector:name:object:"),
                (this, sel!(c"desenEnvironmentChanged:"), name, nil()),
            );
        }
        send::<_, ()>(
            center,
            sel!(c"addObserver:selector:name:object:"),
            (this, sel!(c"desenKeyboardFrame:"), ffi::UIKeyboardWillChangeFrameNotification, nil()),
        );
    }
    Ok(())
}

/// Launches once the view has its size: the whole environment, a fresh
/// seed, no cursors (a touch pointer shows none), then the first tick at
/// once, so the window never shows an empty layer.
fn launch(this: Id_, state: &ViewState) {
    let Some(readings) = read(this, state) else { return };
    if readings.viewport.width <= 0.0 || readings.viewport.height <= 0.0 {
        return;
    }
    let seed = match fresh_seed() {
        Ok(seed) => seed,
        Err(error) => {
            report(&format!("cannot launch: {error}"));
            return;
        }
    };
    let now = state.driver.now();
    let launched = state.driver.with_session(|session| {
        session.set_readings(now, readings);
        session.set_cursors(Vec::new());
        session.launch(now, seed)
    });
    report_problems(state);
    if launched == Some(true) {
        tick_now(state);
        state.updates.start(&state.driver, &report);
        schedule(state);
    }
}

/// Reads the environment again; a change goes to the core and, when the
/// viewport changed, is drawn at once. Before launch, a first layout
/// launches.
fn reread(this: Id_, state: &ViewState) {
    let Some(launched) = state.driver.with_session(|s| s.launched()) else { return };
    if !launched {
        launch(this, state);
        return;
    }
    let Some(readings) = read(this, state) else { return };
    let before = state.driver.with_session(|s| s.readings().cloned()).flatten();
    if before.as_ref() == Some(&readings) {
        return;
    }
    let resized = before.is_none_or(|b| b.viewport != readings.viewport || b.density != readings.density);
    state.deliver(Pending::Readings(readings));
    if resized {
        tick_now(state);
    }
    schedule(state);
}

/// Delivers what was queued and plans the next tick.
pub(super) fn after_messages(state: &ViewState) {
    state.drain();
    schedule(state);
}

/// Runs a tick now and shows its frame, then carries out its requests.
pub(super) fn tick_now(state: &ViewState) {
    take_http_replies(state);
    take_media_replies(state);
    state.updates.pump(&state.driver, &report);
    state.drain();
    // SAFETY: the layer is the view's own, retained by its state, which
    // lives while the view does; every tick runs in a main-thread callback.
    let Some(ticked) = (unsafe { state.frames.tick(&state.driver, state.layer(), &report) }) else { return };
    #[cfg(feature = "native-tests")]
    state.observed.ticked(&state.driver, &ticked);
    super::drop::observed(state, &ticked.inputs);
    report_diagnostics(&ticked.diagnostics);
    semantics::tick(state, ticked.semantics, ticked.density, &ticked.requests);
    apply_requests(state, ticked.requests);
    paint_media(state);
    #[cfg(feature = "native-tests")]
    super::observation::text(state);
}

/// The view a state belongs to: the layer's delegate is its view.
fn view_of(state: &ViewState) -> Id_ {
    // SAFETY: the layer is the view's own and live; `-delegate` returns the
    // view, +0.
    state.layer.as_ref().map_or_else(nil, |layer| unsafe { send(layer.as_ptr(), sel!(c"delegate"), ()) })
}

/// Ticks when the planner says so: at a vsync that a tick is owed at, or
/// from the timer.
fn tick_if_owed(state: &ViewState, vsync: bool) {
    take_http_replies(state);
    take_media_replies(state);
    state.updates.pump(&state.driver, &report);
    let now = state.driver.now();
    if state.driver.with_session(|s| s.ticks(now, vsync)) == Some(true) {
        tick_now(state);
    }
    schedule(state);
}

fn schedule(state: &ViewState) {
    let busy = state.media.borrow().as_ref().is_some_and(|media| media.pending())
        || state.http.borrow().pending()
        || state.updates.pending();
    state.frames.schedule(&state.driver, busy, &report);
    #[cfg(feature = "native-tests")]
    state.observed.scheduled(&state.frames);
}

fn report_problems(state: &ViewState) {
    for problem in state.driver.with_session(Session::take_problems).unwrap_or_default() {
        report(&problem.0);
    }
}

fn take_http_replies(state: &ViewState) {
    let responses = state.http.borrow_mut().take();
    for error in state.http.borrow_mut().take_cookie_errors() {
        report(&error.to_string());
    }
    for error in state.http.borrow_mut().take_credential_errors() {
        report(&error.to_string());
    }
    for response in responses {
        state.deliver(Pending::Response(response));
    }
}

/// Carries out the tick's requests, in order (09 §5.2); stored values are
/// already written.
fn apply_requests(state: &ViewState, requests: Vec<ShellRequest>) {
    // The edit menu takes no step while the requests apply, also when a
    // UIKit call among them completes a dismissal; it takes one after
    // them. No borrow is held across UIKit.
    let begun = state.menu.try_borrow_mut().map(|mut menu| menu.begin_requests()).is_ok();
    // A close, also one a request's own platform call brings in, leaves
    // the rest unapplied.
    state.driver.apply(requests, |request| {
        match request {
            ShellRequest::MediaOpen(request) => {
                let id = request.id;
                let prepared = {
                    let files = state.files.borrow();
                    desen_shell_apple::platform::media::PreparedMedia::new(*request, &files)
                };
                let result = prepared.and_then(|prepared| {
                    state
                        .media
                        .borrow_mut()
                        .as_mut()
                        .ok_or(Error::Unavailable("native media owner"))
                        .and_then(|media| media.open_prepared(prepared))
                });
                if let Err(error) = result {
                    media_error(state, id, &error.to_string());
                }
            }
            ShellRequest::MediaUpdate { id, settings } => {
                let result = state
                    .media
                    .borrow_mut()
                    .as_mut()
                    .ok_or(Error::Unavailable("native media owner"))
                    .and_then(|media| media.update(id, settings));
                if let Err(error) = result {
                    media_error(state, id, &error.to_string());
                }
            }
            ShellRequest::MediaClose { id } => {
                if let Some(media) = state.media.borrow_mut().as_mut() {
                    media.close(id);
                }
                state.media_frames.borrow_mut().remove(&id);
            }

            ShellRequest::TextInput(session) => {
                let view = view_of(state);
                // UIKit hears of a change while the document it reads is
                // still the one before it, and again after.
                let will = state.text.borrow().change(&session);
                let heard = if view.is_null() {
                    None
                } else {
                    // SAFETY: the view is the live view this state belongs
                    // to; requests are applied on the main thread; no borrow
                    // is held.
                    unsafe { text::will_change(view, state, will) }
                };
                // A view that closed meanwhile takes nothing more: its close
                // ended the client and let the keyboard go.
                if state.driver.is_closing() {
                    return;
                }
                let applied = state.text.borrow_mut().apply(&session);
                if view.is_null() {
                    return;
                }
                // SAFETY: as above.
                unsafe { text::did_change(view, state, heard) };
                // Nor does one that closed in answer: its keyboard stays gone.
                if !state.driver.is_closing() {
                    // SAFETY: as above.
                    unsafe { text::applied(view, state, &session, applied) };
                }
            }
            ShellRequest::CredentialStore { slot, value, persist } => {
                if let Err(error) = state.http.borrow_mut().store_credential(slot, value, persist) {
                    report(&error.to_string());
                }
            }
            ShellRequest::CredentialClear { slots } => {
                if let Err(error) = state.http.borrow_mut().clear_credentials(&slots) {
                    report(&error.to_string());
                }
            }
            ShellRequest::Http(request) => {
                if let Err(error) = state.http.borrow_mut().send(request) {
                    report(&format!("HTTP request failed: {error}"));
                }
            }
            ShellRequest::ImageFetch { id, url } => {
                if let Err(error) = state.http.borrow_mut().send_image(id, url) {
                    report(&format!("Image request failed: {error}"));
                }
            }
            ShellRequest::HttpCancel { id } => state.http.borrow_mut().cancel(id),
            ShellRequest::ClipboardWrite { text } => {
                if let Err(error) = clipboard_write(&text) {
                    report(&format!("cannot write to the clipboard: {error}"));
                }
            }
            ShellRequest::OpenUrl { url } => {
                if let Err(error) = open_url(&url) {
                    report(&format!("cannot open URL: {error}"));
                }
            }
            ShellRequest::DragOffer { id, input, pointer, effect, text, files, image, image_required } => {
                outgoing::prepare(
                    state,
                    outgoing::Offer { id, input, pointer, effect, text, files, image, image_required },
                );
            }
            ShellRequest::DragPrepare {
                mode,
                id,
                input,
                pointer,
                effect,
                text,
                files,
                image,
                image_required,
                source_epoch,
                ..
            } => {
                outgoing::prepare_native(
                    state,
                    mode,
                    outgoing::Offer { id, input, pointer, effect, text, files, image, image_required },
                    source_epoch,
                );
            }
            ShellRequest::DragAdmission { id, started } => outgoing::admitted(state, id, started),
            ShellRequest::RequestCancel { id } => {
                state.outgoing_drag.borrow_mut().cancel(id);
                outgoing::refresh(state);
            }
            // The system requests this shell does not carry out yet end
            // with `unsupported` (09 §5.3).
            ShellRequest::ClipboardRead { id }
            | ShellRequest::FileOpen { id, .. }
            | ShellRequest::FileSave { id, .. }
            | ShellRequest::DirectoryOpen { id }
            | ShellRequest::Store { id, .. } => {
                state.deliver(Pending::Data(DataReply {
                    request: id,
                    part: DataPart::Error {
                        kind: DataErrorKind::Unsupported,
                        message: "the iOS shell does not carry out this request".into(),
                    },
                }));
            }
            // The edit menu opens once the tick's other requests are
            // applied (09 §5.10 item 4).
            ShellRequest::EditMenu { kind, position, anchor, commands, token } => {
                #[cfg(feature = "native-tests")]
                super::observation::menu_request(state, Some((kind, &commands)));
                match state.menu.try_borrow_mut() {
                    Ok(mut menu) => menu.request(kind, position, anchor, commands, token),
                    Err(_) => report("the edit menu is busy: its request is dropped"),
                }
            }
            ShellRequest::EditMenuClose => {
                #[cfg(feature = "native-tests")]
                super::observation::menu_request(state, None);
                match state.menu.try_borrow_mut() {
                    Ok(mut menu) => menu.close(),
                    Err(_) => report("the edit menu is busy: its close is dropped"),
                }
            }
            // A touch pointer shows no cursor (09 §5.8); a native shell
            // leaves the address alone (09 §5.11).
            _ => {}
        }
    });
    if begun && let Ok(mut menu) = state.menu.try_borrow_mut() {
        menu.end_requests();
    }
    super::menu::apply(state);
}

fn clipboard_write(text: &str) -> Result<(), Error> {
    let board = ClassRef::get(c"UIPasteboard")?;
    let text = NSString::new(text)?;
    // SAFETY: `+generalPasteboard` is +0; `-setString:` takes NSString.
    unsafe {
        let board: Id_ = send(board.as_object(), sel!(c"generalPasteboard"), ());
        send::<_, ()>(board, sel!(c"setString:"), (text.as_object(),));
    }
    Ok(())
}

fn open_url(source: &str) -> Result<(), Error> {
    let _main = MainThread::get()?;
    let url = url::checked(source)?;
    let app = ClassRef::get(c"UIApplication")?;
    let dictionary = ClassRef::get(c"NSDictionary")?;
    // SAFETY: `+sharedApplication` and `+dictionary` are +0;
    // `-openURL:options:completionHandler:` takes (NSURL *, NSDictionary *,
    // block) and allows a nil completion handler.
    unsafe {
        let app: Id_ = send(app.as_object(), sel!(c"sharedApplication"), ());
        let options: Id_ = send(dictionary.as_object(), sel!(c"dictionary"), ());
        send::<_, ()>(app, sel!(c"openURL:options:completionHandler:"), (url.as_object(), options, nil()));
    }
    Ok(())
}

/// A view takes the focus until it closes.
extern "C" fn can_become_first_responder(this: Id_, _cmd: Sel) -> BOOL {
    if state_of(this).is_some_and(|state| !state.driver.is_closing()) { YES } else { NO }
}

fn super_view() -> Option<ClassRef> {
    ClassRef::get(c"UIView").ok()
}

extern "C" fn layout_subviews(this: Id_, _cmd: Sel) {
    autoreleasepool(|| {
        if let Some(parent) = super_view() {
            // SAFETY: `-[UIView layoutSubviews]` takes nothing.
            unsafe { send_super::<_, ()>(this, parent, sel!(c"layoutSubviews"), ()) };
        }
        if let Some(state) = state_of(this) {
            reread(this, state);
        }
    })
}

extern "C" fn safe_area_changed(this: Id_, _cmd: Sel) {
    autoreleasepool(|| {
        if let Some(parent) = super_view() {
            // SAFETY: `-[UIView safeAreaInsetsDidChange]` takes nothing.
            unsafe { send_super::<_, ()>(this, parent, sel!(c"safeAreaInsetsDidChange"), ()) };
        }
        if let Some(state) = state_of(this) {
            reread(this, state);
        }
    })
}

/// The touches of one event, in `phase`, as pointer inputs.
fn touched(this: Id_, set: Id_, event: Id_, phase: Phase) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // SAFETY: `set` is an NSSet of live UITouches for this callback;
        // `-allObjects` returns a +0 NSArray; `-modifierFlags` (iOS 13.4)
        // and `-buttonMask` (iOS 13.4) return NSInteger; each touch's
        // getters return the C types sent;
        // `-locationInView:` takes a UIView and returns CGPoint.
        unsafe {
            let (flags, button_mask): (isize, isize) = if event.is_null() {
                (0, 0)
            } else {
                (send(event, sel!(c"modifierFlags"), ()), send(event, sel!(c"buttonMask"), ()))
            };
            let all: Id_ = send(set, sel!(c"allObjects"), ());
            let count: usize = send(all, sel!(c"count"), ());
            for index in 0..count {
                let touch: Id_ = send(all, sel!(c"objectAtIndex:"), (index,));
                let kind: isize = send(touch, sel!(c"type"), ());
                let location: NSPoint = send(touch, sel!(c"locationInView:"), (this,));
                let fields = TouchFields {
                    touch: touch as usize,
                    phase,
                    kind: touches::pointer_type(kind),
                    position: Point { x: location.x as f32, y: location.y as f32 },
                    force: send(touch, sel!(c"force"), ()),
                    max_force: send(touch, sel!(c"maximumPossibleForce"), ()),
                    button_mask,
                    modifiers: touches::modifiers(flags),
                };
                if let Some(input) = state.touches.borrow_mut().input(fields) {
                    #[cfg(feature = "native-tests")]
                    state.observed.touched(input.kind);
                    state.driver.push(Pending::Input(InputKind::Pointer(input)));
                }
            }
        }
        after_messages(state);
    })
}

extern "C" fn touches_began(this: Id_, _cmd: Sel, set: Id_, event: Id_) {
    touched(this, set, event, Phase::Began);
}

extern "C" fn touches_moved(this: Id_, _cmd: Sel, set: Id_, event: Id_) {
    touched(this, set, event, Phase::Moved);
}

extern "C" fn touches_ended(this: Id_, _cmd: Sel, set: Id_, event: Id_) {
    touched(this, set, event, Phase::Ended);
}

extern "C" fn touches_cancelled(this: Id_, _cmd: Sel, set: Id_, event: Id_) {
    touched(this, set, event, Phase::Cancelled);
}

extern "C" fn desen_frame(this: Id_, _cmd: Sel, _link: Id_) {
    autoreleasepool(|| {
        if let Some(state) = state_of(this) {
            #[cfg(feature = "native-tests")]
            state.observed.fired(true);
            tick_if_owed(state, true);
        }
    })
}

extern "C" fn desen_timer(this: Id_, _cmd: Sel, _timer: Id_) {
    autoreleasepool(|| {
        if let Some(state) = state_of(this) {
            #[cfg(feature = "native-tests")]
            state.observed.fired(false);
            tick_if_owed(state, false);
        }
    })
}

extern "C" fn traits_changed(this: Id_, _cmd: Sel) {
    autoreleasepool(|| {
        if let Some(state) = state_of(this) {
            reread(this, state);
        }
    })
}

extern "C" fn environment_changed(this: Id_, _cmd: Sel, _notification: Id_) {
    autoreleasepool(|| {
        // The game controller framework may post off the main thread:
        // the change is read again there, never here.
        if MainThread::get().is_err() {
            // SAFETY: `-performSelectorOnMainThread:withObject:waitUntilDone:`
            // is NSObject's and safe on any thread; it retains the view
            // until the main thread has run `desenEnvironmentChanged:`.
            unsafe {
                send::<_, ()>(
                    this,
                    sel!(c"performSelectorOnMainThread:withObject:waitUntilDone:"),
                    (sel!(c"desenEnvironmentChanged:"), nil(), NO),
                )
            };
            return;
        }
        if let Some(state) = state_of(this) {
            reread(this, state);
        }
    })
}

/// The on-screen keyboard moved: what it covers of the view leaves the
/// viewport (schema/05 `responsive.viewport`).
extern "C" fn keyboard_frame(this: Id_, _cmd: Sel, notification: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // SAFETY: the notification is live for the callback; `-userInfo`
        // returns a +0 dictionary whose frame value is an NSValue holding a
        // CGRect in the screen's coordinates; the view converts it with
        // `-convertRect:fromCoordinateSpace:` (CGRect, id) → CGRect.
        let overlap = unsafe {
            let info: Id_ = send(notification, sel!(c"userInfo"), ());
            let value: Id_ = if info.is_null() {
                nil()
            } else {
                send(info, sel!(c"objectForKey:"), (ffi::UIKeyboardFrameEndUserInfoKey,))
            };
            let window: Id_ = send(this, sel!(c"window"), ());
            let scene: Id_ = if window.is_null() { nil() } else { send(window, sel!(c"windowScene"), ()) };
            let screen: Id_ = if scene.is_null() { nil() } else { send(scene, sel!(c"screen"), ()) };
            if value.is_null() || screen.is_null() {
                return;
            }
            let frame: NSRect = send(value, sel!(c"CGRectValue"), ());
            let space: Id_ = send(screen, sel!(c"coordinateSpace"), ());
            let local: NSRect = send(this, sel!(c"convertRect:fromCoordinateSpace:"), (frame, space));
            let bounds: NSRect = send(this, sel!(c"bounds"), ());
            readings::keyboard_overlap(
                bounds.origin.y,
                bounds.origin.y + bounds.size.height,
                local.origin.y,
                local.origin.y + local.size.height,
            )
        };
        state.keyboard_overlap.set(overlap);
        reread(this, state);
    })
}

extern "C" fn dealloc(this: Id_, _cmd: Sel) {
    // SAFETY: `+defaultCenter` is +0 and `-removeObserver:` takes the
    // observer; the state box was leaked by `new` and is freed only here.
    unsafe {
        if let Ok(center) = ClassRef::get(c"NSNotificationCenter") {
            let center: Id_ = send(center.as_object(), sel!(c"defaultCenter"), ());
            send::<_, ()>(center, sel!(c"removeObserver:"), (this,));
        }
        if let Some(Ok((_, offset))) = CLASS.get() {
            let slot = this.cast::<u8>().offset(*offset).cast::<*mut ViewState>();
            let state = slot.read();
            if !state.is_null() {
                slot.write(std::ptr::null_mut());
                // The edit menu's callbacks find no view before the state goes.
                semantics::close(&*state);
                super::menu::forget_view(&*state);
                super::drop::cancel(&*state);
                (*state).outgoing_drag.borrow_mut().clear();
                drop(Box::from_raw(state));
            }
        }
    }
    if let Some(parent) = super_view() {
        // SAFETY: `-[UIView dealloc]` takes nothing; `this` is not used
        // after it.
        unsafe { send_super::<_, ()>(this, parent, sel!(c"dealloc"), ()) };
    }
}

fn media_error(state: &ViewState, id: u64, message: &str) {
    if let Some(media) = state.media.borrow_mut().as_mut() {
        media.close(id);
    }
    state.media_frames.borrow_mut().remove(&id);
    report(&format!("native media {id}: {message}"));
    state.deliver(Pending::Data(DataReply {
        request: id,
        part: DataPart::Update {
            value: ReplyValue::Record(vec![
                ("status".into(), ReplyValue::Text("error".into())),
                ("duration".into(), ReplyValue::None),
                ("natural-size".into(), ReplyValue::None),
            ]),
        },
    }));
}
fn take_media_replies(state: &ViewState) {
    if state.driver.is_closing() {
        return;
    }
    let poll = state.media.borrow_mut().as_mut().map(|media| media.poll()).unwrap_or_default();
    for reply in poll.data {
        if reply.current() {
            state.deliver(Pending::Data(reply.data));
        }
    }
    for frame in poll.frames {
        if frame.current() {
            state.media_frames.borrow_mut().insert(frame.image.id, frame);
        }
    }
    paint_media(state);
}
fn paint_media(state: &ViewState) {
    if state.driver.is_closing() {
        return;
    }
    let ids: Vec<u64> = state.media_frames.borrow().keys().copied().collect();
    for id in ids {
        let current = state.media_frames.borrow().get(&id).is_some_and(|frame| frame.current());
        if !current {
            state.media_frames.borrow_mut().remove(&id);
            continue;
        }
        if state.driver.with_session(|session| session.accepts_media(id)) != Some(true) {
            continue;
        }
        let Some(frame) = state.media_frames.borrow_mut().remove(&id) else { continue };
        if !frame.current() {
            continue;
        }
        let damage = state.driver.with_session(|session| session.media(frame.image)).flatten();
        if let Some(frame) = damage {
            // SAFETY: the layer is the actual retained view layer; this is
            // a main-thread native callback. No core Frame is requested.
            unsafe {
                state.frames.present_again(&state.driver, state.layer(), &frame.damage, &report);
            }
        } else {
            report("native media frame was rejected by the current renderer");
        }
    }
}

/// The existing smoke's ABI step also checks the live interaction's admission.
#[cfg(feature = "native-tests")]
pub(super) fn check_outgoing_drag_early_contact(view: &DesenView) -> Result<(), String> {
    outgoing::check_early_contact(view.as_object())
}

/// The native smoke verifies the actual installed delegate ABI, not only Rust signatures.
#[cfg(feature = "native-tests")]
pub(super) fn check_outgoing_drag_methods() -> Result<(), String> {
    use super::objc::{protocol_method_types, strip_offsets};
    let methods: Vec<_> = methods()
        .into_iter()
        .filter(|method| method.sel.to_bytes().starts_with(b"dragInteraction:"))
        .collect();
    if methods.len() != 9 {
        return Err(format!("expected nine actual UIKit drag callbacks, got {}", methods.len()));
    }
    for method in methods {
        let required = method.sel == c"dragInteraction:itemsForBeginningSession:";
        let declared = protocol_method_types(c"UIDragInteractionDelegate", method.sel, required)
            .ok_or_else(|| format!("no UIDragInteractionDelegate method {:?}", method.sel))?;
        if method.types != strip_offsets(&declared) {
            return Err(format!("{:?} is {} where UIKit declares {declared}", method.sel, method.types));
        }
    }
    Ok(())
}

#[cfg(test)]
mod native_external_drop_registration_regression {
    use super::*;
    #[test]
    fn the_actual_uikit_view_registers_external_drop_callbacks_with_their_sdk_abis() {
        extern "C" fn event(_: Id_, _: Sel, _: Id_, _: Id_) {}
        extern "C" fn boolean(_: Id_, _: Sel, _: Id_, _: Id_) -> BOOL {
            NO
        }
        extern "C" fn object(_: Id_, _: Sel, _: Id_, _: Id_) -> Id_ {
            nil()
        }
        let void = method(c"void", event as extern "C" fn(Id_, Sel, Id_, Id_)).types;
        let boolean = method(c"boolean", boolean as extern "C" fn(Id_, Sel, Id_, Id_) -> BOOL).types;
        let object = method(c"object", object as extern "C" fn(Id_, Sel, Id_, Id_) -> Id_).types;
        let actual = methods();
        for (selector, expected) in [
            (c"dropInteraction:canHandleSession:", &boolean),
            (c"dropInteraction:sessionDidEnter:", &void),
            (c"dropInteraction:sessionDidUpdate:", &object),
            (c"dropInteraction:sessionDidExit:", &void),
            (c"dropInteraction:performDrop:", &void),
            (c"dropInteraction:sessionDidEnd:", &void),
        ] {
            let matching: Vec<_> = actual.iter().filter(|m| m.sel == selector).collect();
            assert_eq!(matching.len(), 1, "actual UIKit external drop callback {selector:?}");
            assert_eq!(&matching[0].types, expected, "UIKit delegate callback ABI {selector:?}");
            assert_ne!(matching[0].imp as usize, 0);
        }
    }
}

#[cfg(test)]
mod native_outgoing_drag_registration_regression {
    use super::*;
    #[test]
    fn the_actual_uikit_view_registers_outgoing_drag_lifecycle_callbacks_once() {
        let actual = methods();
        for selector in [
            c"dragInteraction:itemsForBeginningSession:",
            c"dragInteraction:previewForLiftingItem:session:",
            c"dragInteraction:sessionWillBegin:",
            c"dragInteraction:sessionDidMove:",
            c"dragInteraction:session:didEndWithOperation:",
            c"dragInteraction:sessionDidTransferItems:",
            c"dragInteraction:sessionAllowsMoveOperation:",
        ] {
            let found: Vec<_> = actual.iter().filter(|method| method.sel == selector).collect();
            assert_eq!(found.len(), 1, "missing actual UIKit outgoing drag callback {selector:?}");
            assert_ne!(found[0].imp as usize, 0);
            let declared =
                super::super::objc::protocol_method_types(c"UIDragInteractionDelegate", selector, true)
                    .or_else(|| {
                        super::super::objc::protocol_method_types(
                            c"UIDragInteractionDelegate",
                            selector,
                            false,
                        )
                    });
            assert_eq!(
                declared.map(|types| super::super::objc::strip_offsets(&types)),
                Some(found[0].types.clone())
            );
        }
        assert!(outgoing::check_close_custody().is_ok());
    }
}

/// Observes a real neutral NSItemProvider without a UIDragSession or gesture.
#[cfg(feature = "native-tests")]
#[derive(Debug)]
pub struct NativeDragProviderPhase {
    pub data: Option<Vec<u8>>,
    pub error: bool,
    pub phase: u8,
}

#[cfg(feature = "native-tests")]
pub fn native_drag_provider_phase_zero(_mt: MainThread) -> Result<NativeDragProviderPhase, String> {
    let (data, error, phase) = outgoing::provider_phase_zero()?;
    Ok(NativeDragProviderPhase { data, error, phase })
}
