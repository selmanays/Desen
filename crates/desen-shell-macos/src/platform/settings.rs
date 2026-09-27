//! The user's settings and the environment's changes (09 §4.5, 07 §17
//! item 4): the double-click interval, key repeat and the caret's blink,
//! and the notifications that tell the view to read the environment
//! again (locale, time zone, accessibility, the app becoming active).
//!
//! macOS posts nothing when the double-click interval or key repeat
//! change; they change in System Settings, another app, so the view reads
//! them again whenever the app becomes active.

use super::appkit;
use super::ffi::{self, Object};
use super::foundation::NSString;
use super::objc::{ClassRef, Message, Sel, nil, sel, send};
use crate::runtime::environment::PlatformSettings;

/// The settings as they are now.
pub fn platform_settings() -> PlatformSettings {
    let interval = |getter: Sel| {
        let Ok(cls) = ClassRef::get(c"NSEvent") else { return 0.0 };
        // SAFETY: `+doubleClickInterval`, `+keyRepeatDelay` and
        // `+keyRepeatInterval` take nothing and return NSTimeInterval.
        unsafe { send::<_, f64>(cls.as_object(), getter, ()) }
    };
    PlatformSettings::from_macos(
        interval(sel!(c"doubleClickInterval")),
        interval(sel!(c"keyRepeatDelay")),
        interval(sel!(c"keyRepeatInterval")),
        default_number("NSTextInsertionPointBlinkPeriodOn"),
        default_number("NSTextInsertionPointBlinkPeriodOff"),
    )
}

/// A number the user set in the defaults (the global domain included),
/// or `None` where they set none.
fn default_number(key: &str) -> Option<f64> {
    let cls = ClassRef::get(c"NSUserDefaults").ok()?;
    let key = NSString::new(key).ok()?;
    // SAFETY: `+standardUserDefaults` returns the +0 shared defaults;
    // `-objectForKey:` takes an NSString and returns a +0 object or nil;
    // `-respondsToSelector:` takes a SEL and returns BOOL; `-doubleValue`
    // (NSNumber, NSString) returns double.
    unsafe {
        let defaults: *mut Object = send(cls.as_object(), sel!(c"standardUserDefaults"), ());
        if defaults.is_null() {
            return None;
        }
        let value: *mut Object = send(defaults, sel!(c"objectForKey:"), (key.as_object(),));
        if value.is_null()
            || !super::objc::bool_of(send::<_, ffi::BOOL>(
                value,
                sel!(c"respondsToSelector:"),
                (sel!(c"doubleValue"),),
            ))
        {
            return None;
        }
        Some(send::<_, f64>(value, sel!(c"doubleValue"), ()))
    }
}

/// The notification centers the view listens to, with what it hears
/// there.
fn centers() -> Vec<(*mut Object, Vec<*mut Object>)> {
    let mut centers = Vec::new();
    // SAFETY: `+defaultCenter` returns the +0 shared center; the four
    // names are immutable global strings; `+sharedWorkspace` returns the
    // +0 shared workspace, `-notificationCenter` its +0 center.
    unsafe {
        if let Ok(cls) = ClassRef::get(c"NSNotificationCenter") {
            let center: *mut Object = send(cls.as_object(), sel!(c"defaultCenter"), ());
            if !center.is_null() {
                centers.push((
                    center,
                    vec![
                        ffi::NSCurrentLocaleDidChangeNotification,
                        ffi::NSSystemTimeZoneDidChangeNotification,
                        ffi::NSApplicationDidBecomeActiveNotification,
                    ],
                ));
            }
        }
        if let Some(workspace) = appkit::shared_workspace() {
            let center: *mut Object = send(workspace, sel!(c"notificationCenter"), ());
            if !center.is_null() {
                centers
                    .push((center, vec![ffi::NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification]));
            }
        }
    }
    centers
}

/// Has `view`'s `desenSettingsChanged:` called for each change.
///
/// # Safety
/// `view` is a live object whose `desenSettingsChanged:` takes one
/// object; it stops observing ([`stop_observing`]) before it goes.
pub unsafe fn observe(view: *mut Object) {
    for (center, names) in centers() {
        for name in names {
            // SAFETY: `-addObserver:selector:name:object:` takes (id, SEL,
            // NSNotificationName nullable, id nullable) and keeps the
            // observer unretained; the caller vouches for the selector and
            // for stopping.
            unsafe {
                send::<_, ()>(
                    center,
                    sel!(c"addObserver:selector:name:object:"),
                    (view, sel!(c"desenSettingsChanged:"), name, nil()),
                )
            };
        }
    }
}

/// Has `view`'s `desenWillTerminate:` called when the app is about to
/// end: it ends with `exit`, which runs no destructor.
///
/// # Safety
/// As for [`observe`], for `desenWillTerminate:`.
pub unsafe fn observe_termination(view: *mut Object) {
    let Ok(cls) = ClassRef::get(c"NSNotificationCenter") else { return };
    // SAFETY: `+defaultCenter` returns the +0 shared center;
    // `-addObserver:selector:name:object:` takes (id, SEL,
    // NSNotificationName nullable, id nullable) and keeps the observer
    // unretained; the name is an immutable global string; the caller
    // vouches for the selector and for stopping.
    unsafe {
        let center: *mut Object = send(cls.as_object(), sel!(c"defaultCenter"), ());
        if !center.is_null() {
            send::<_, ()>(
                center,
                sel!(c"addObserver:selector:name:object:"),
                (view, sel!(c"desenWillTerminate:"), ffi::NSApplicationWillTerminateNotification, nil()),
            );
        }
    }
}

/// Undoes [`observe`] and [`observe_termination`]; harmless when there is
/// nothing to undo.
///
/// # Safety
/// `view` is a live object.
pub unsafe fn stop_observing(view: *mut Object) {
    for (center, _) in centers() {
        // SAFETY: `-removeObserver:` takes an id.
        unsafe { send::<_, ()>(center, sel!(c"removeObserver:"), (view,)) };
    }
}

/// Posts a notification the view listens to, as the system would: for a
/// smoke run, which cannot change the user's settings.
pub fn post_locale_change() {
    let Ok(cls) = ClassRef::get(c"NSNotificationCenter") else { return };
    // SAFETY: `+defaultCenter` returns the +0 shared center;
    // `-postNotificationName:object:` takes (NSNotificationName, id
    // nullable); the name is an immutable global string.
    unsafe {
        let center: *mut Object = send(cls.as_object(), sel!(c"defaultCenter"), ());
        if !center.is_null() {
            send::<_, ()>(
                center,
                sel!(c"postNotificationName:object:"),
                (ffi::NSCurrentLocaleDidChangeNotification, nil()),
            );
        }
    }
}

/// Drops the cached time zone, so the next read has the system's.
pub fn reset_time_zone() {
    let Ok(cls) = ClassRef::get(c"NSTimeZone") else { return };
    // SAFETY: `+resetSystemTimeZone` takes nothing.
    unsafe { send::<_, ()>(cls.as_object(), sel!(c"resetSystemTimeZone"), ()) }
}
