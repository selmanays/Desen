//! Typed AppKit wrappers: the application without a nib or Info.plist,
//! menus and their items, the window, the screen, events and the system
//! settings the environment reads. Each wrapper is one audited send.

use desen_frame::{ColorScheme, Contrast, Direction};

use crate::keys::KeyFields;

use super::ffi::{self, BOOL, Object};
use super::foundation::{NSArray, NSString, new_object};
use super::objc::{
    ClassRef, Error, Id, MainThread, Message, NSEdgeInsets, NSPoint, NSRect, NSSize, Sel, bool_of, nil,
    object_type, sel, send, to_bool,
};

object_type!(NSApplication, NSWindow, NSMenu, NSMenuItem, NSEvent);

pub const ACTIVATION_POLICY_REGULAR: isize = 0;
pub const ACTIVATION_POLICY_ACCESSORY: isize = 1;
pub const ACTIVATION_POLICY_PROHIBITED: isize = 2;
/// Titled, closable, miniaturizable, resizable.
pub const WINDOW_STYLE: usize = 1 | 2 | 4 | 8;
const STYLE_FULL_SCREEN: usize = 1 << 14;
const BACKING_BUFFERED: usize = 2;
const OCCLUSION_VISIBLE: usize = 1 << 1;
const TABBING_DISALLOWED: isize = 2;
const EVENT_TYPE_APPLICATION_DEFINED: usize = 15;
/// `NSTerminateNow`.
pub const TERMINATE_NOW: usize = 1;
const LAYOUT_RIGHT_TO_LEFT: isize = 1;
/// `NSEventSubtypeTabletPoint`.
const SUBTYPE_TABLET_POINT: i16 = 1;

impl NSApplication {
    /// The shared application, created on first use.
    pub fn shared(_mt: MainThread) -> Result<Id<NSApplication>, Error> {
        let cls = ClassRef::get(c"NSApplication")?;
        // SAFETY: `+sharedApplication` returns the +0 singleton (creating
        // it); main thread.
        let ptr: *mut Object = unsafe { send(cls.as_object(), sel!(c"sharedApplication"), ()) };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSApplication sharedApplication]"))
    }

    /// Regular: a Dock icon and the menu bar. Accessory: neither, and the
    /// app is never activated by showing a window.
    pub fn set_policy(&self, policy: isize) -> bool {
        // SAFETY: `-setActivationPolicy:` takes NSApplicationActivationPolicy
        // (NSInteger) and returns BOOL.
        bool_of(unsafe { send::<_, BOOL>(self.as_object(), sel!(c"setActivationPolicy:"), (policy,)) })
    }

    /// The application keeps a weak reference to its delegate; nil clears
    /// it.
    pub fn set_delegate(&self, delegate: *mut Object) {
        // SAFETY: `-setDelegate:` takes an object conforming to
        // NSApplicationDelegate (unretained), or nil.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setDelegate:"), (delegate,)) }
    }

    /// The menu AppKit fills with the system's services.
    pub fn set_services_menu(&self, menu: &NSMenu) {
        // SAFETY: `-setServicesMenu:` takes an NSMenu.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setServicesMenu:"), (menu.as_object(),)) }
    }

    /// The menu AppKit lists the app's windows in.
    pub fn set_windows_menu(&self, menu: &NSMenu) {
        // SAFETY: `-setWindowsMenu:` takes an NSMenu.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setWindowsMenu:"), (menu.as_object(),)) }
    }

    pub fn set_main_menu(&self, menu: &NSMenu) {
        // SAFETY: `-setMainMenu:` takes an NSMenu.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setMainMenu:"), (menu.as_object(),)) }
    }

    /// `-activate` (macOS 14).
    pub fn activate(&self) {
        // SAFETY: `-activate` takes nothing.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"activate"), ()) }
    }

    pub fn is_active(&self) -> bool {
        // SAFETY: `-isActive` returns BOOL.
        bool_of(unsafe { send::<_, BOOL>(self.as_object(), sel!(c"isActive"), ()) })
    }

    /// Runs the event loop until `stop:` and one more event.
    pub fn run(&self) {
        // SAFETY: `-run` takes nothing; main thread.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"run"), ()) }
    }

    /// Stops `run`: `stop:` takes effect after the next event, so an
    /// application-defined one is posted.
    pub fn stop_and_wake(&self) {
        let Ok(event_cls) = ClassRef::get(c"NSEvent") else { return };
        // SAFETY: `-stop:` takes an id sender. `+otherEventWithType:
        // location:modifierFlags:timestamp:windowNumber:context:subtype:
        // data1:data2:` takes (NSEventType, NSPoint, NSEventModifierFlags,
        // NSTimeInterval, NSInteger, id, short, NSInteger, NSInteger) and
        // returns +0; `-postEvent:atStart:` takes (NSEvent *, BOOL).
        unsafe {
            send::<_, ()>(self.as_object(), sel!(c"stop:"), (nil(),));
            let event: *mut Object = send(
                event_cls.as_object(),
                sel!(c"otherEventWithType:location:modifierFlags:timestamp:windowNumber:context:subtype:data1:data2:"),
                (EVENT_TYPE_APPLICATION_DEFINED, NSPoint::default(), 0usize, 0.0f64, 0isize, nil(), 0i16, 0isize, 0isize),
            );
            if !event.is_null() {
                send::<_, ()>(self.as_object(), sel!(c"postEvent:atStart:"), (event, to_bool(true)));
            }
        }
    }

    /// Dispatches an event as the event loop does.
    pub fn send_event(&self, event: &NSEvent) {
        // SAFETY: `-sendEvent:` takes an NSEvent; main thread.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"sendEvent:"), (event.as_object(),)) }
    }

    /// Quits through the delegate's `applicationShouldTerminate:`.
    pub fn terminate(&self) {
        // SAFETY: `-terminate:` takes an id sender.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"terminate:"), (nil(),)) }
    }

    /// The app's effective appearance, as light or dark.
    pub fn color_scheme(&self) -> ColorScheme {
        // SAFETY: NSApplication answers `-effectiveAppearance`.
        unsafe { color_scheme_of(self.as_object()) }
    }

    /// The direction of the user's language.
    pub fn layout_direction(&self) -> Direction {
        // SAFETY: `-userInterfaceLayoutDirection` returns
        // NSUserInterfaceLayoutDirection (NSInteger).
        let direction: isize = unsafe { send(self.as_object(), sel!(c"userInterfaceLayoutDirection"), ()) };
        if direction == LAYOUT_RIGHT_TO_LEFT { Direction::Rtl } else { Direction::Ltr }
    }
}

/// The effective appearance of an app, a window or a view, as light or
/// dark.
///
/// # Safety
/// `object` is a live NSApplication, NSWindow or NSView (each answers
/// `-effectiveAppearance`); main thread.
pub unsafe fn color_scheme_of(object: *mut Object) -> ColorScheme {
    // SAFETY: `-effectiveAppearance` returns a +0 NSAppearance;
    // `-bestMatchFromAppearancesWithNames:` takes an NSArray of appearance
    // names and returns a +0 name or nil; the two names are immutable
    // global strings.
    let dark = unsafe {
        let appearance: *mut Object = send(object, sel!(c"effectiveAppearance"), ());
        if appearance.is_null() {
            return ColorScheme::Light;
        }
        let Ok(names) = NSArray::of(&[ffi::NSAppearanceNameAqua, ffi::NSAppearanceNameDarkAqua]) else {
            return ColorScheme::Light;
        };
        let best: *mut Object =
            send(appearance, sel!(c"bestMatchFromAppearancesWithNames:"), (names.as_object(),));
        !best.is_null()
            && bool_of(send::<_, BOOL>(best, sel!(c"isEqualToString:"), (ffi::NSAppearanceNameDarkAqua,)))
    };
    if dark { ColorScheme::Dark } else { ColorScheme::Light }
}

/// The shared `NSWorkspace`, +0.
pub fn shared_workspace() -> Option<*mut Object> {
    let cls = ClassRef::get(c"NSWorkspace").ok()?;
    // SAFETY: `+sharedWorkspace` returns the +0 singleton.
    let workspace: *mut Object = unsafe { send(cls.as_object(), sel!(c"sharedWorkspace"), ()) };
    (!workspace.is_null()).then_some(workspace)
}

/// The accessibility display settings: reduce motion, reduce
/// transparency, increase contrast.
pub fn accessibility() -> (bool, bool, Contrast) {
    let Some(workspace) = shared_workspace() else { return (false, false, Contrast::Standard) };
    // SAFETY: the three getters take nothing and return BOOL.
    unsafe {
        let get = |sel: Sel| bool_of(send::<_, BOOL>(workspace, sel, ()));
        let contrast = if get(sel!(c"accessibilityDisplayShouldIncreaseContrast")) {
            Contrast::More
        } else {
            Contrast::Standard
        };
        (
            get(sel!(c"accessibilityDisplayShouldReduceMotion")),
            get(sel!(c"accessibilityDisplayShouldReduceTransparency")),
            contrast,
        )
    }
}

impl NSMenu {
    pub fn new(_mt: MainThread) -> Result<Id<NSMenu>, Error> {
        // SAFETY: `-[NSMenu init]` is its designated initializer; main thread.
        unsafe { new_object(c"NSMenu") }
    }

    pub fn add(&self, item: &NSMenuItem) {
        // SAFETY: `-addItem:` takes an NSMenuItem (retained by the menu).
        unsafe { send::<_, ()>(self.as_object(), sel!(c"addItem:"), (item.as_object(),)) }
    }

    pub fn set_title(&self, title: &str) -> Result<(), Error> {
        let title = NSString::new(title)?;
        // SAFETY: `-setTitle:` takes an NSString.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setTitle:"), (title.as_object(),)) };
        Ok(())
    }

    /// Whether AppKit enables and disables the items by asking their
    /// targets (`validateMenuItem:`).
    pub fn set_autoenables_items(&self, on: bool) {
        // SAFETY: `-setAutoenablesItems:` takes BOOL.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setAutoenablesItems:"), (to_bool(on),)) }
    }

    /// Shows the menu with its top left at `at` in `view`'s coordinates and
    /// returns once it closed, whether an item was chosen: AppKit tracks
    /// the menu in a loop of its own meanwhile.
    ///
    /// # Safety
    /// `view` is a live NSView in a window; main thread.
    pub unsafe fn pop_up(&self, at: NSPoint, view: *mut Object) -> bool {
        // SAFETY: `-popUpMenuPositioningItem:atLocation:inView:` takes
        // (NSMenuItem * nullable, NSPoint, NSView * nullable) and returns
        // BOOL; the caller vouches for the view.
        bool_of(unsafe {
            send::<_, BOOL>(
                self.as_object(),
                sel!(c"popUpMenuPositioningItem:atLocation:inView:"),
                (nil(), at, view),
            )
        })
    }

    /// Closes the menu if it shows; its `pop_up` then returns.
    pub fn cancel_tracking(&self) {
        // SAFETY: `-cancelTracking` takes nothing.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"cancelTracking"), ()) }
    }

    pub fn items(&self) -> Vec<*mut Object> {
        // SAFETY: `-numberOfItems` returns NSInteger; `-itemAtIndex:` takes
        // NSInteger and returns a +0 NSMenuItem.
        unsafe {
            let count: isize = send(self.as_object(), sel!(c"numberOfItems"), ());
            (0..count).map(|i| send(self.as_object(), sel!(c"itemAtIndex:"), (i,))).collect()
        }
    }
}

impl NSMenuItem {
    /// An item that sends `action` along the responder chain (nil target).
    pub fn new(
        _mt: MainThread,
        title: &str,
        action: Option<Sel>,
        key: &str,
    ) -> Result<Id<NSMenuItem>, Error> {
        let cls = ClassRef::get(c"NSMenuItem")?;
        let title = NSString::new(title)?;
        let key = NSString::new(key)?;
        // SAFETY: `-initWithTitle:action:keyEquivalent:` takes (NSString *,
        // SEL nullable, NSString *) and returns +1.
        let ptr: *mut Object = unsafe {
            let raw: *mut Object = send(cls.as_object(), sel!(c"alloc"), ());
            send(
                raw,
                sel!(c"initWithTitle:action:keyEquivalent:"),
                (title.as_object(), action.unwrap_or_else(Sel::null), key.as_object()),
            )
        };
        // SAFETY: nil or +1.
        unsafe { Id::from_owned(ptr.cast()) }
            .ok_or(Error::Nil("-[NSMenuItem initWithTitle:action:keyEquivalent:]"))
    }

    /// A separator line.
    pub fn separator(_mt: MainThread) -> Result<Id<NSMenuItem>, Error> {
        let cls = ClassRef::get(c"NSMenuItem")?;
        // SAFETY: `+separatorItem` returns a +0 NSMenuItem.
        let ptr: *mut Object = unsafe { send(cls.as_object(), sel!(c"separatorItem"), ()) };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSMenuItem separatorItem]"))
    }

    /// The modifiers of the key equivalent (`NSEventModifierFlags`).
    pub fn set_modifiers(&self, flags: u64) {
        // SAFETY: `-setKeyEquivalentModifierMask:` takes
        // NSEventModifierFlags (NSUInteger).
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setKeyEquivalentModifierMask:"), (flags as usize,)) }
    }

    pub fn modifiers(&self) -> u64 {
        // SAFETY: `-keyEquivalentModifierMask` returns NSEventModifierFlags.
        let flags: usize = unsafe { send(self.as_object(), sel!(c"keyEquivalentModifierMask"), ()) };
        flags as u64
    }

    /// The object the item sends its action to; nil is the responder
    /// chain. The item does not retain it.
    pub fn set_target(&self, target: *mut Object) {
        // SAFETY: `-setTarget:` takes an id (weak).
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setTarget:"), (target,)) }
    }

    pub fn set_submenu(&self, menu: &NSMenu) {
        // SAFETY: `-setSubmenu:` takes an NSMenu.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setSubmenu:"), (menu.as_object(),)) }
    }

    /// Borrows an item a menu holds.
    ///
    /// # Safety
    /// `item` is a live NSMenuItem that outlives the returned reference.
    pub unsafe fn from_ptr<'a>(item: *mut Object) -> Option<&'a NSMenuItem> {
        // SAFETY: forwarded to the caller; `NSMenuItem` is zero-sized.
        unsafe { item.cast::<NSMenuItem>().as_ref() }
    }

    pub fn title(&self) -> String {
        // SAFETY: `-title` returns a +0 NSString.
        let ptr: *mut Object = unsafe { send(self.as_object(), sel!(c"title"), ()) };
        // SAFETY: nil or a live NSString.
        unsafe { NSString::retained(ptr) }.map(|s| s.to_string_lossy()).unwrap_or_default()
    }

    pub fn action(&self) -> Sel {
        // SAFETY: `-action` returns a SEL or NULL.
        unsafe { send(self.as_object(), sel!(c"action"), ()) }
    }

    pub fn key_equivalent(&self) -> String {
        // SAFETY: `-keyEquivalent` returns a +0 NSString.
        let ptr: *mut Object = unsafe { send(self.as_object(), sel!(c"keyEquivalent"), ()) };
        // SAFETY: nil or a live NSString.
        unsafe { NSString::retained(ptr) }.map(|s| s.to_string_lossy()).unwrap_or_default()
    }

    /// The item's submenu, +0, or nil.
    pub fn submenu(&self) -> *mut Object {
        // SAFETY: `-submenu` returns a +0 NSMenu or nil.
        unsafe { send(self.as_object(), sel!(c"submenu"), ()) }
    }
}

impl NSWindow {
    /// A titled, closable, miniaturizable, resizable window with `size`
    /// points of content. It is not released when closed (an `Id` owns
    /// it), keeps at least `min` points of content and never becomes a
    /// tab.
    pub fn new(_mt: MainThread, size: NSSize, min: NSSize, title: &str) -> Result<Id<NSWindow>, Error> {
        let cls = ClassRef::get(c"NSWindow")?;
        let rect = NSRect { origin: NSPoint { x: 0.0, y: 0.0 }, size };
        // SAFETY: `-initWithContentRect:styleMask:backing:defer:` takes
        // (NSRect, NSWindowStyleMask, NSBackingStoreType, BOOL), returns +1.
        let ptr: *mut Object = unsafe {
            let raw: *mut Object = send(cls.as_object(), sel!(c"alloc"), ());
            send(
                raw,
                sel!(c"initWithContentRect:styleMask:backing:defer:"),
                (rect, WINDOW_STYLE, BACKING_BUFFERED, to_bool(false)),
            )
        };
        // SAFETY: nil or +1.
        let window: Id<NSWindow> =
            unsafe { Id::from_owned(ptr.cast()) }.ok_or(Error::Nil("-[NSWindow initWithContentRect:…]"))?;
        let title = NSString::new(title)?;
        // SAFETY: `-setReleasedWhenClosed:` takes BOOL (NO while an Id owns
        // the window); `-setTitle:` takes NSString; `-setContentMinSize:`
        // takes NSSize; `-setTabbingMode:` takes NSWindowTabbingMode
        // (NSInteger).
        unsafe {
            send::<_, ()>(window.as_object(), sel!(c"setReleasedWhenClosed:"), (to_bool(false),));
            send::<_, ()>(window.as_object(), sel!(c"setTitle:"), (title.as_object(),));
            send::<_, ()>(window.as_object(), sel!(c"setContentMinSize:"), (min,));
            send::<_, ()>(window.as_object(), sel!(c"setTabbingMode:"), (TABBING_DISALLOWED,));
        }
        Ok(window)
    }

    /// Saves and restores the window's frame under `name` in the user
    /// defaults; a saved frame replaces the current one at once.
    pub fn set_frame_autosave_name(&self, name: &str) -> Result<(), Error> {
        let name = NSString::new(name)?;
        // SAFETY: `-setFrameAutosaveName:` takes NSString and returns BOOL.
        unsafe { send::<_, BOOL>(self.as_object(), sel!(c"setFrameAutosaveName:"), (name.as_object(),)) };
        Ok(())
    }

    /// Makes `view` the content view (the window retains it) and the
    /// first responder.
    pub fn set_content_view(&self, view: *mut Object) {
        // SAFETY: `-setContentView:` takes an NSView; `-makeFirstResponder:`
        // takes NSResponder and returns BOOL. `view` is a live NSView.
        unsafe {
            send::<_, ()>(self.as_object(), sel!(c"setContentView:"), (view,));
            send::<_, BOOL>(self.as_object(), sel!(c"makeFirstResponder:"), (view,));
        }
    }

    /// Lets go of the content view and the delegate: the window releases
    /// the view.
    pub fn remove_content_view(&self) {
        // SAFETY: `-setDelegate:` and `-setContentView:` take nil.
        unsafe {
            send::<_, ()>(self.as_object(), sel!(c"setDelegate:"), (nil(),));
            send::<_, ()>(self.as_object(), sel!(c"setContentView:"), (nil(),));
        }
    }

    /// The window keeps a weak reference to its delegate.
    pub fn set_delegate(&self, delegate: *mut Object) {
        // SAFETY: `-setDelegate:` takes an object conforming to
        // NSWindowDelegate (unretained).
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setDelegate:"), (delegate,)) }
    }

    pub fn center(&self) {
        // SAFETY: `-center` takes nothing.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"center"), ()) }
    }

    pub fn make_key_and_order_front(&self) {
        // SAFETY: `-makeKeyAndOrderFront:` takes an id sender.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"makeKeyAndOrderFront:"), (nil(),)) }
    }

    /// The window's own appearance: dark, light, or with `None` the
    /// app's again.
    pub fn set_appearance(&self, dark: Option<bool>) {
        let appearance = dark.and_then(|dark| {
            let cls = ClassRef::get(c"NSAppearance").ok()?;
            // SAFETY: the two names are immutable global strings AppKit
            // sets before our code runs; `+appearanceNamed:` takes one and
            // returns a +0 NSAppearance or nil.
            Some(unsafe {
                let name = if dark { ffi::NSAppearanceNameDarkAqua } else { ffi::NSAppearanceNameAqua };
                send::<_, *mut Object>(cls.as_object(), sel!(c"appearanceNamed:"), (name,))
            })
        });
        // SAFETY: `-setAppearance:` takes an NSAppearance or nil.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setAppearance:"), (appearance.unwrap_or_else(nil),)) }
    }

    /// Shows the window without activating the app.
    pub fn order_front_regardless(&self) {
        // SAFETY: `-orderFrontRegardless` takes nothing.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"orderFrontRegardless"), ()) }
    }

    /// Takes the window off the screen without closing it.
    pub fn order_out(&self) {
        // SAFETY: `-orderOut:` takes an id sender.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"orderOut:"), (nil(),)) }
    }

    pub fn set_frame_origin(&self, origin: NSPoint) {
        // SAFETY: `-setFrameOrigin:` takes NSPoint (screen coordinates).
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setFrameOrigin:"), (origin,)) }
    }

    /// Resizes the content area to `size` points, synchronously.
    pub fn set_content_size(&self, size: NSSize) {
        // SAFETY: `-setContentSize:` takes NSSize.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setContentSize:"), (size,)) }
    }

    /// Closes as the Close menu item does (through `windowShouldClose:`).
    pub fn perform_close(&self) {
        // SAFETY: `-performClose:` takes an id sender.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"performClose:"), (nil(),)) }
    }

    pub fn frame(&self) -> NSRect {
        // SAFETY: `-frame` returns NSRect; the receiver is non-nil.
        unsafe { send(self.as_object(), sel!(c"frame"), ()) }
    }

    pub fn backing_scale(&self) -> f64 {
        // SAFETY: `-backingScaleFactor` returns CGFloat (f64 on 64-bit).
        unsafe { send(self.as_object(), sel!(c"backingScaleFactor"), ()) }
    }

    pub fn is_key(&self) -> bool {
        // SAFETY: `-isKeyWindow` returns BOOL.
        bool_of(unsafe { send::<_, BOOL>(self.as_object(), sel!(c"isKeyWindow"), ()) })
    }

    /// On screen and not fully covered: a display link can fire for it and
    /// the user can see it.
    pub fn shows_frames(&self) -> bool {
        // SAFETY: `-isVisible` returns BOOL; `-occlusionState` returns
        // NSWindowOcclusionState (NSUInteger).
        unsafe {
            let visible = bool_of(send::<_, BOOL>(self.as_object(), sel!(c"isVisible"), ()));
            let occlusion: usize = send(self.as_object(), sel!(c"occlusionState"), ());
            visible && occlusion & OCCLUSION_VISIBLE != 0
        }
    }

    pub fn is_full_screen(&self) -> bool {
        // SAFETY: `-styleMask` returns NSWindowStyleMask (NSUInteger).
        let mask: usize = unsafe { send(self.as_object(), sel!(c"styleMask"), ()) };
        mask & STYLE_FULL_SCREEN != 0
    }

    pub fn number(&self) -> isize {
        // SAFETY: `-windowNumber` returns NSInteger.
        unsafe { send(self.as_object(), sel!(c"windowNumber"), ()) }
    }

    /// Where a point of the window is in Quartz's global display
    /// coordinates (top-left origin of the primary display).
    pub fn point_to_display(&self, point: NSPoint) -> Option<ffi::CGPoint> {
        let screen = self.rect_to_screen(NSRect { origin: point, size: NSSize::default() }).origin;
        let cls = ClassRef::get(c"NSScreen").ok()?;
        // SAFETY: `+screens` returns a +0 NSArray of NSScreens whose first
        // is the primary display; `-frame` returns NSRect.
        let primary: NSRect = unsafe {
            let screens: *mut Object = send(cls.as_object(), sel!(c"screens"), ());
            if screens.is_null() {
                return None;
            }
            let first: *mut Object = send(screens, sel!(c"firstObject"), ());
            if first.is_null() {
                return None;
            }
            send(first, sel!(c"frame"), ())
        };
        Some(ffi::CGPoint { x: screen.x, y: primary.size.height - screen.y })
    }

    /// The visible frame (without the menu bar and the Dock) of the main
    /// screen, the one a new window opens on; `None` without a screen.
    pub fn main_screen_visible_frame(_mt: MainThread) -> Option<NSRect> {
        // SAFETY: `+mainScreen` returns a +0 NSScreen or nil; `-visibleFrame`
        // returns NSRect.
        unsafe {
            let cls = ClassRef::get(c"NSScreen").ok()?;
            let screen: *mut Object = send(cls.as_object(), sel!(c"mainScreen"), ());
            if screen.is_null() {
                return None;
            }
            Some(send(screen, sel!(c"visibleFrame"), ()))
        }
    }

    /// The content rect of a window made by [`NSWindow::new`] whose frame
    /// is `frame`.
    pub fn content_rect_for_frame(frame: NSRect) -> Result<NSRect, Error> {
        let cls = ClassRef::get(c"NSWindow")?;
        // SAFETY: `+contentRectForFrameRect:styleMask:` takes (NSRect,
        // NSWindowStyleMask) and returns NSRect.
        Ok(unsafe {
            send(cls.as_object(), sel!(c"contentRectForFrameRect:styleMask:"), (frame, WINDOW_STYLE))
        })
    }

    /// The visible frame (without the menu bar and the Dock) of the
    /// window's screen, else of the main screen.
    pub fn visible_screen_frame(&self) -> Option<NSRect> {
        // SAFETY: `-screen` returns a +0 NSScreen or nil; `+mainScreen` the
        // same; `-visibleFrame` returns NSRect.
        unsafe {
            let mut screen: *mut Object = send(self.as_object(), sel!(c"screen"), ());
            if screen.is_null() {
                let cls = ClassRef::get(c"NSScreen").ok()?;
                screen = send(cls.as_object(), sel!(c"mainScreen"), ());
            }
            if screen.is_null() {
                return None;
            }
            Some(send(screen, sel!(c"visibleFrame"), ()))
        }
    }

    /// Screen coordinates (bottom-left origin) to the window's base
    /// coordinates.
    pub fn point_from_screen(&self, point: NSPoint) -> NSPoint {
        // SAFETY: `-convertPointFromScreen:` takes and returns NSPoint.
        unsafe { send(self.as_object(), sel!(c"convertPointFromScreen:"), (point,)) }
    }

    pub fn rect_to_screen(&self, rect: NSRect) -> NSRect {
        // SAFETY: `-convertRectToScreen:` takes and returns NSRect.
        unsafe { send(self.as_object(), sel!(c"convertRectToScreen:"), (rect,)) }
    }

    /// The window's frame view: the content view's superview.
    pub fn frame_view(&self) -> *mut Object {
        // SAFETY: `-contentView` returns a +0 NSView or nil; `-superview`
        // the same.
        unsafe {
            let content: *mut Object = send(self.as_object(), sel!(c"contentView"), ());
            if content.is_null() {
                return nil();
            }
            send(content, sel!(c"superview"), ())
        }
    }

    /// Sends an event as if the application had dispatched it.
    pub fn send_event(&self, event: &NSEvent) {
        // SAFETY: `-sendEvent:` takes an NSEvent.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"sendEvent:"), (event.as_object(),)) }
    }
}

/// View geometry, for any NSView.
///
/// # Safety
/// `view` is a live NSView and the caller is on the main thread.
pub unsafe fn view_bounds(view: *mut Object) -> NSRect {
    // SAFETY: `-bounds` returns NSRect; forwarded to the caller.
    unsafe { send(view, sel!(c"bounds"), ()) }
}

/// # Safety
/// As for [`view_bounds`].
pub unsafe fn view_window(view: *mut Object) -> Option<Id<NSWindow>> {
    // SAFETY: `-window` returns a +0 NSWindow or nil.
    unsafe { Id::retain(send::<_, *mut Object>(view, sel!(c"window"), ()).cast()) }
}

/// The safe area insets of a view (macOS 11), zero outside the notch.
///
/// # Safety
/// As for [`view_bounds`].
pub unsafe fn view_safe_area(view: *mut Object) -> NSEdgeInsets {
    // SAFETY: `-safeAreaInsets` returns NSEdgeInsets.
    unsafe { send(view, sel!(c"safeAreaInsets"), ()) }
}

/// A point in the window's base coordinates in the view's coordinates.
///
/// # Safety
/// As for [`view_bounds`].
pub unsafe fn view_point_from_window(view: *mut Object, point: NSPoint) -> NSPoint {
    // SAFETY: `-convertPoint:fromView:` takes (NSPoint, NSView nullable)
    // and returns NSPoint; nil means the window's base coordinates.
    unsafe { send(view, sel!(c"convertPoint:fromView:"), (point, nil())) }
}

/// A point in the view's coordinates in the window's base coordinates.
///
/// # Safety
/// As for [`view_bounds`].
pub unsafe fn view_point_to_window(view: *mut Object, point: NSPoint) -> NSPoint {
    // SAFETY: `-convertPoint:toView:` takes (NSPoint, NSView nullable) and
    // returns NSPoint; nil means the window's base coordinates.
    unsafe { send(view, sel!(c"convertPoint:toView:"), (point, nil())) }
}

/// A rect in the view's coordinates in the window's base coordinates.
///
/// # Safety
/// As for [`view_bounds`].
pub unsafe fn view_rect_to_window(view: *mut Object, rect: NSRect) -> NSRect {
    // SAFETY: `-convertRect:toView:` takes (NSRect, NSView nullable) and
    // returns NSRect.
    unsafe { send(view, sel!(c"convertRect:toView:"), (rect, nil())) }
}

/// The fields of an `NSEvent` the shell reads. Only the readers valid for
/// an event's type may be called on it.
impl NSEvent {
    /// Borrows the event AppKit passed to a handler.
    ///
    /// # Safety
    /// `event` is a live NSEvent that outlives the returned reference.
    pub unsafe fn from_ptr<'a>(event: *mut Object) -> Option<&'a NSEvent> {
        // SAFETY: forwarded to the caller; `NSEvent` is zero-sized.
        unsafe { event.cast::<NSEvent>().as_ref() }
    }

    /// Where the event happened in `view`'s coordinates. An event that no
    /// window owns (made from a `CGEvent`) is in screen coordinates.
    ///
    /// # Safety
    /// `view` is a live NSView in `window`, on the main thread.
    pub unsafe fn location_in(&self, view: *mut Object, window: &NSWindow) -> NSPoint {
        // SAFETY: `-window` returns a +0 NSWindow or nil;
        // `-locationInWindow` returns NSPoint.
        unsafe {
            let own: *mut Object = send(self.as_object(), sel!(c"window"), ());
            let mut point: NSPoint = send(self.as_object(), sel!(c"locationInWindow"), ());
            if own.is_null() {
                point = window.point_from_screen(point);
            }
            view_point_from_window(view, point)
        }
    }

    /// The physical modifier state at a drag callback, independent of our
    /// previous key events. NSEvent declares this class method as NSUInteger.
    pub fn current_modifier_flags() -> Option<u64> {
        let cls = ClassRef::get(c"NSEvent").ok()?;
        // SAFETY: +modifierFlags takes no arguments and returns NSUInteger.
        let flags: usize = unsafe { send(cls.as_object(), sel!(c"modifierFlags"), ()) };
        Some(flags as u64)
    }

    pub fn modifier_flags(&self) -> u64 {
        // SAFETY: `-modifierFlags` returns NSEventModifierFlags (NSUInteger).
        let flags: usize = unsafe { send(self.as_object(), sel!(c"modifierFlags"), ()) };
        flags as u64
    }

    /// Mouse events only.
    pub fn button_number(&self) -> i64 {
        // SAFETY: `-buttonNumber` returns NSInteger; valid for mouse events.
        let number: isize = unsafe { send(self.as_object(), sel!(c"buttonNumber"), ()) };
        number as i64
    }

    /// Mouse button and tablet events only.
    pub fn pressure(&self) -> f32 {
        // SAFETY: `-pressure` returns float; valid for mouse events.
        unsafe { send(self.as_object(), sel!(c"pressure"), ()) }
    }

    /// Mouse events only: whether a tablet pen made it.
    pub fn is_tablet_point(&self) -> bool {
        // SAFETY: `-subtype` returns NSEventSubtype (short); valid for
        // mouse events.
        let subtype: i16 = unsafe { send(self.as_object(), sel!(c"subtype"), ()) };
        subtype == SUBTYPE_TABLET_POINT
    }

    /// Scroll events only: `(scrollingDeltaX, scrollingDeltaY)`.
    pub fn scrolling_delta(&self) -> (f64, f64) {
        // SAFETY: both return CGFloat; valid for scroll-wheel events.
        unsafe {
            (
                send(self.as_object(), sel!(c"scrollingDeltaX"), ()),
                send(self.as_object(), sel!(c"scrollingDeltaY"), ()),
            )
        }
    }

    /// Scroll events only.
    pub fn has_precise_deltas(&self) -> bool {
        // SAFETY: returns BOOL; valid for scroll-wheel events.
        bool_of(unsafe { send::<_, BOOL>(self.as_object(), sel!(c"hasPreciseScrollingDeltas"), ()) })
    }

    /// Scroll and gesture events: `NSEventPhase`.
    pub fn phase(&self) -> u64 {
        // SAFETY: `-phase` returns NSEventPhase (NSUInteger).
        let phase: usize = unsafe { send(self.as_object(), sel!(c"phase"), ()) };
        phase as u64
    }

    /// Scroll events only: `NSEventPhase` of the inertia.
    pub fn momentum_phase(&self) -> u64 {
        // SAFETY: `-momentumPhase` returns NSEventPhase (NSUInteger).
        let phase: usize = unsafe { send(self.as_object(), sel!(c"momentumPhase"), ()) };
        phase as u64
    }

    /// `-type`: `NSEventType`.
    pub fn event_type(&self) -> usize {
        // SAFETY: `-type` returns NSEventType (NSUInteger); valid for every
        // event.
        unsafe { send(self.as_object(), sel!(c"type"), ()) }
    }

    /// The window the event belongs to, +0, or nil.
    pub fn window_ptr(&self) -> *mut Object {
        // SAFETY: `-window` returns a +0 NSWindow or nil.
        unsafe { send(self.as_object(), sel!(c"window"), ()) }
    }

    /// Key events only: the fields [`keys`](crate::keys) names a press
    /// from.
    pub fn key_fields(&self) -> KeyFields {
        let text = |ptr: *mut Object| {
            // SAFETY: the getters below return a +0 NSString or nil.
            unsafe { NSString::retained(ptr) }.map(|s| s.to_string_lossy()).unwrap_or_default()
        };
        // SAFETY: valid for key-down and key-up events: `-keyCode` returns
        // unsigned short; `-characters` and `-charactersIgnoringModifiers`
        // return a +0 NSString; `-charactersByApplyingModifiers:` (macOS
        // 10.15) takes NSEventModifierFlags and returns a +0 NSString or
        // nil; `-isARepeat` returns BOOL.
        unsafe {
            KeyFields {
                key_code: send(self.as_object(), sel!(c"keyCode"), ()),
                characters: text(send(self.as_object(), sel!(c"characters"), ())),
                unmodified: text(send(self.as_object(), sel!(c"charactersByApplyingModifiers:"), (0usize,))),
                ignoring: text(send(self.as_object(), sel!(c"charactersIgnoringModifiers"), ())),
                modifier_flags: self.modifier_flags(),
                repeat: bool_of(send::<_, BOOL>(self.as_object(), sel!(c"isARepeat"), ())),
            }
        }
    }

    /// Key, key-up and flags-changed events: `-keyCode`.
    pub fn key_code(&self) -> u16 {
        // SAFETY: `-keyCode` returns unsigned short; valid for key and
        // flags-changed events.
        unsafe { send(self.as_object(), sel!(c"keyCode"), ()) }
    }

    /// Magnify events only.
    pub fn magnification(&self) -> f64 {
        // SAFETY: `-magnification` returns CGFloat; valid for magnify events.
        unsafe { send(self.as_object(), sel!(c"magnification"), ()) }
    }

    /// Discrete swipe events: NSEvent.h declares CGFloat deltaX/deltaY.
    pub fn swipe_delta(&self) -> (f64, f64) {
        // SAFETY: called only for AppKit swipeWithEvent: NSEvent objects.
        unsafe { (send(self.as_object(), sel!(c"deltaX"), ()), send(self.as_object(), sel!(c"deltaY"), ())) }
    }

    /// Rotate events: AppKit's relative counterclockwise degrees.
    pub fn rotation(&self) -> f32 {
        // SAFETY: NSEvent.h declares -rotation as float, not CGFloat.
        unsafe { send(self.as_object(), sel!(c"rotation"), ()) }
    }

    /// A mouse event for `window` at `location` (window base coordinates).
    pub fn mouse(
        kind: usize,
        location: NSPoint,
        modifier_flags: usize,
        window: &NSWindow,
        clicks: isize,
        pressure: f32,
    ) -> Result<Id<NSEvent>, Error> {
        let cls = ClassRef::get(c"NSEvent")?;
        // SAFETY: `+mouseEventWithType:location:modifierFlags:timestamp:
        // windowNumber:context:eventNumber:clickCount:pressure:` takes
        // (NSEventType, NSPoint, NSEventModifierFlags, NSTimeInterval,
        // NSInteger, id, NSInteger, NSInteger, float) and returns +0.
        let ptr: *mut Object = unsafe {
            send(
                cls.as_object(),
                sel!(c"mouseEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:clickCount:pressure:"),
                (kind, location, modifier_flags, 0.0f64, window.number(), nil(), 0isize, clicks, pressure),
            )
        };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSEvent mouseEventWithType:…]"))
    }

    /// A tracking-area enter or exit event for `window` at `location`.
    pub fn enter_exit(kind: usize, location: NSPoint, window: &NSWindow) -> Result<Id<NSEvent>, Error> {
        let cls = ClassRef::get(c"NSEvent")?;
        // SAFETY: `+enterExitEventWithType:location:modifierFlags:timestamp:
        // windowNumber:context:eventNumber:trackingNumber:userData:` takes
        // (NSEventType, NSPoint, NSEventModifierFlags, NSTimeInterval,
        // NSInteger, id, NSInteger, NSInteger, void *) and returns +0.
        let ptr: *mut Object = unsafe {
            send(
                cls.as_object(),
                sel!(c"enterExitEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:trackingNumber:userData:"),
                (kind, location, 0usize, 0.0f64, window.number(), nil(), 0isize, 0isize, std::ptr::null_mut::<std::ffi::c_void>()),
            )
        };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSEvent enterExitEventWithType:…]"))
    }

    /// A key event for `window`, as the keyboard makes one: `kind` is
    /// key-down, key-up or flags-changed.
    #[allow(clippy::too_many_arguments)]
    pub fn key(
        kind: usize,
        modifier_flags: usize,
        window: &NSWindow,
        characters: &str,
        ignoring: &str,
        repeat: bool,
        key_code: u16,
    ) -> Result<Id<NSEvent>, Error> {
        let cls = ClassRef::get(c"NSEvent")?;
        let characters = NSString::new(characters)?;
        let ignoring = NSString::new(ignoring)?;
        // SAFETY: `+keyEventWithType:location:modifierFlags:timestamp:
        // windowNumber:context:characters:charactersIgnoringModifiers:
        // isARepeat:keyCode:` takes (NSEventType, NSPoint,
        // NSEventModifierFlags, NSTimeInterval, NSInteger, id, NSString *,
        // NSString *, BOOL, unsigned short) and returns +0.
        let ptr: *mut Object = unsafe {
            send(
                cls.as_object(),
                sel!(c"keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:"),
                (
                    kind,
                    NSPoint::default(),
                    modifier_flags,
                    0.0f64,
                    window.number(),
                    nil(),
                    characters.as_object(),
                    ignoring.as_object(),
                    to_bool(repeat),
                    key_code,
                ),
            )
        };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSEvent keyEventWithType:…]"))
    }

    /// The `NSEvent` of a Quartz event.
    ///
    /// # Safety
    /// `event` is a live `CGEventRef`.
    pub unsafe fn from_cg(event: ffi::CFTypeRef) -> Result<Id<NSEvent>, Error> {
        let cls = ClassRef::get(c"NSEvent")?;
        // SAFETY: `+eventWithCGEvent:` takes a CGEventRef (copied) and
        // returns +0.
        let ptr: *mut Object = unsafe {
            send(cls.as_object(), sel!(c"eventWithCGEvent:"), (event.cast_mut().cast::<Object>(),))
        };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSEvent eventWithCGEvent:]"))
    }
}
