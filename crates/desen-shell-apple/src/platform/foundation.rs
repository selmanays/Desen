//! Typed Foundation wrappers. Each is one audited message send.

use std::ffi::CStr;

use super::ffi::{self, BOOL, Object};
#[cfg(target_os = "macos")]
use super::objc::NSRect;
use super::objc::{
    ClassRef, Error, Id, Message, NSRange, Sel, bool_of, nil, object_type, sel, send, to_bool,
};
use desen_shell_native::environment::LocaleCodes;

object_type!(NSString, NSArray, NSValue, NSBundle, NSTimer, NSDate, NSRunLoop);

/// `+alloc` then `-init`.
///
/// # Safety
/// `class`'s plain `-init` is its designated initializer (or covers it) and
/// is safe to call on any thread the caller is on.
pub unsafe fn new_object<T: Message>(class: &'static CStr) -> Result<Id<T>, Error> {
    let cls = ClassRef::get(class)?;
    // SAFETY: `+new` is `+alloc` then `-init` and returns +1 or nil; the
    // caller vouches for `-init`.
    let ptr: *mut Object = unsafe { send(cls.as_object(), sel!(c"new"), ()) };
    // SAFETY: nil or +1.
    unsafe { Id::from_owned(ptr.cast()) }.ok_or(Error::Nil("+new"))
}

impl NSString {
    /// Copies `s` exactly: interior NULs and a leading U+FEFF included.
    /// (`-initWithBytes:length:encoding:` with UTF-8 drops a leading
    /// U+FEFF as a byte order mark, so the string is built from UTF-16.)
    pub fn new(s: &str) -> Result<Id<NSString>, Error> {
        let units: Vec<u16> = s.encode_utf16().collect();
        NSString::from_utf16(&units)
    }

    pub fn from_utf16(units: &[u16]) -> Result<Id<NSString>, Error> {
        let cls = ClassRef::get(c"NSString")?;
        // SAFETY: `+alloc` takes nothing and returns a +1 instance.
        let raw: *mut Object = unsafe { send(cls.as_object(), sel!(c"alloc"), ()) };
        // SAFETY: `-initWithCharacters:length:` takes (const unichar *,
        // NSUInteger), copies `len` units and returns +1 or nil (then it has
        // released `raw`).
        let ptr: *mut Object =
            unsafe { send(raw, sel!(c"initWithCharacters:length:"), (units.as_ptr(), units.len())) };
        // SAFETY: `ptr` is nil or +1.
        unsafe { Id::from_owned(ptr.cast()) }.ok_or(Error::Nil("-[NSString initWithCharacters:length:]"))
    }

    pub fn len_utf16(&self) -> usize {
        // SAFETY: `-length` takes nothing and returns NSUInteger.
        unsafe { send(self.as_object(), sel!(c"length"), ()) }
    }

    pub fn to_utf16(&self) -> Vec<u16> {
        let len = self.len_utf16();
        let mut units = vec![0u16; len];
        // SAFETY: `-getCharacters:range:` takes (unichar *, NSRange) and
        // writes `range.length` units; the buffer holds exactly `len` and
        // the range is the whole string, so it cannot throw.
        unsafe {
            send::<_, ()>(
                self.as_object(),
                sel!(c"getCharacters:range:"),
                (units.as_mut_ptr(), NSRange { location: 0, length: len }),
            )
        };
        units
    }

    /// Lone surrogates become U+FFFD.
    pub fn to_string_lossy(&self) -> String {
        String::from_utf16_lossy(&self.to_utf16())
    }

    pub fn equals(&self, other: &NSString) -> bool {
        // SAFETY: `-isEqualToString:` takes an NSString and returns BOOL.
        bool_of(unsafe { send::<_, BOOL>(self.as_object(), sel!(c"isEqualToString:"), (other.as_object(),)) })
    }

    /// Retains the +0 string an API returned.
    ///
    /// # Safety
    /// `ptr` is nil or a live NSString.
    pub unsafe fn retained(ptr: *mut Object) -> Option<Id<NSString>> {
        // SAFETY: forwarded to the caller.
        unsafe { Id::retain(ptr.cast()) }
    }
}

impl NSArray {
    /// An array of the given objects.
    pub fn of(objects: &[*mut Object]) -> Result<Id<NSArray>, Error> {
        let cls = ClassRef::get(c"NSArray")?;
        // SAFETY: `+arrayWithObjects:count:` takes (const id *, NSUInteger)
        // of non-nil objects, retains them and returns +0.
        let ptr: *mut Object = unsafe {
            send(cls.as_object(), sel!(c"arrayWithObjects:count:"), (objects.as_ptr(), objects.len()))
        };
        // SAFETY: `ptr` is nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSArray arrayWithObjects:count:]"))
    }

    pub fn count(&self) -> usize {
        // SAFETY: `-count` returns NSUInteger.
        unsafe { send(self.as_object(), sel!(c"count"), ()) }
    }

    /// The first element, +0, or nil when empty.
    pub fn first(&self) -> *mut Object {
        // SAFETY: `-firstObject` returns +0 id or nil.
        unsafe { send(self.as_object(), sel!(c"firstObject"), ()) }
    }
}

/// `valueWithRect:` is macOS Foundation's (UIKit names it `CGRect`).
#[cfg(target_os = "macos")]
impl NSValue {
    /// For tests: a struct argument and, in `rect`, a struct return.
    pub fn from_rect(rect: NSRect) -> Result<Id<NSValue>, Error> {
        let cls = ClassRef::get(c"NSValue")?;
        // SAFETY: `+valueWithRect:` (NSValue+NSValueGeometryExtensions in
        // Foundation on macOS) takes NSRect and returns +0.
        let ptr: *mut Object = unsafe { send(cls.as_object(), sel!(c"valueWithRect:"), (rect,)) };
        // SAFETY: `ptr` is nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSValue valueWithRect:]"))
    }

    pub fn rect(&self) -> NSRect {
        // SAFETY: `-rectValue` returns NSRect; the receiver is non-nil.
        unsafe { send(self.as_object(), sel!(c"rectValue"), ()) }
    }
}

impl NSBundle {
    pub fn main() -> Result<Id<NSBundle>, Error> {
        let cls = ClassRef::get(c"NSBundle")?;
        // SAFETY: `+mainBundle` returns the +0 main bundle.
        let ptr: *mut Object = unsafe { send(cls.as_object(), sel!(c"mainBundle"), ()) };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSBundle mainBundle]"))
    }

    /// `CFBundleIdentifier`; none for a bare executable.
    pub fn identifier(&self) -> Option<String> {
        // SAFETY: `-bundleIdentifier` returns a +0 NSString or nil.
        let ptr: *mut Object = unsafe { send(self.as_object(), sel!(c"bundleIdentifier"), ()) };
        // SAFETY: nil or a live NSString.
        unsafe { NSString::retained(ptr) }.map(|s| s.to_string_lossy())
    }

    /// A text value of the bundle's `Info.plist`; none for a bare
    /// executable, a missing key or a value that is not text.
    pub fn info_text(&self, key: &str) -> Option<String> {
        let key = NSString::new(key).ok()?;
        let string = ClassRef::get(c"NSString").ok()?;
        // SAFETY: `-objectForInfoDictionaryKey:` takes an NSString and
        // returns a +0 object or nil; `-isKindOfClass:` returns BOOL.
        unsafe {
            let value: *mut Object =
                send(self.as_object(), sel!(c"objectForInfoDictionaryKey:"), (key.as_object(),));
            if value.is_null()
                || !bool_of(send::<_, BOOL>(value, sel!(c"isKindOfClass:"), (string.as_object(),)))
            {
                return None;
            }
            NSString::retained(value).map(|s| s.to_string_lossy())
        }
    }

    /// The path of a resource file in the bundle.
    pub fn resource(&self, name: &str, extension: &str) -> Option<String> {
        let name = NSString::new(name).ok()?;
        let extension = NSString::new(extension).ok()?;
        // SAFETY: `-pathForResource:ofType:` takes two NSStrings and returns
        // a +0 NSString or nil.
        let ptr: *mut Object = unsafe {
            send(
                self.as_object(),
                sel!(c"pathForResource:ofType:"),
                (name.as_object(), extension.as_object()),
            )
        };
        // SAFETY: nil or a live NSString.
        unsafe { NSString::retained(ptr) }.map(|s| s.to_string_lossy())
    }
}

/// The codes of the current locale, the formatting locale: the user's
/// language with the Region setting. `countryCode` follows a region
/// override (`@rg=`) too. The auto-updating locale has a change as soon
/// as it is made.
pub fn current_locale() -> Option<LocaleCodes> {
    let cls = ClassRef::get(c"NSLocale").ok()?;
    // SAFETY: `+autoupdatingCurrentLocale` returns a +0 NSLocale that
    // lives through this call; `-languageCode`, `-scriptCode` and `-countryCode` (macOS
    // 10.12) take nothing and return a +0 NSString or nil, which
    // `NSString::retained` takes.
    unsafe {
        let locale: *mut Object = send(cls.as_object(), sel!(c"autoupdatingCurrentLocale"), ());
        if locale.is_null() {
            return None;
        }
        let code = |sel: Sel| NSString::retained(send(locale, sel, ())).map(|s| s.to_string_lossy());
        Some(LocaleCodes {
            language: code(sel!(c"languageCode"))?,
            script: code(sel!(c"scriptCode")),
            region: code(sel!(c"countryCode")),
        })
    }
}

/// `NSTimeZone.localTimeZone.name`: an IANA name.
pub fn time_zone_name() -> Option<String> {
    let cls = ClassRef::get(c"NSTimeZone").ok()?;
    // SAFETY: `+localTimeZone` returns a +0 NSTimeZone; `-name` a +0
    // NSString.
    let name: *mut Object = unsafe {
        let zone: *mut Object = send(cls.as_object(), sel!(c"localTimeZone"), ());
        if zone.is_null() {
            return None;
        }
        send(zone, sel!(c"name"), ())
    };
    // SAFETY: nil or a live NSString.
    unsafe { NSString::retained(name) }.map(|s| s.to_string_lossy())
}

impl NSDate {
    /// A date `seconds` from now.
    pub fn from_now(seconds: f64) -> Result<Id<NSDate>, Error> {
        let cls = ClassRef::get(c"NSDate")?;
        // SAFETY: `+dateWithTimeIntervalSinceNow:` takes NSTimeInterval
        // (double) and returns +0.
        let ptr: *mut Object =
            unsafe { send(cls.as_object(), sel!(c"dateWithTimeIntervalSinceNow:"), (seconds,)) };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSDate dateWithTimeIntervalSinceNow:]"))
    }

    pub fn distant_future() -> Result<Id<NSDate>, Error> {
        let cls = ClassRef::get(c"NSDate")?;
        // SAFETY: `+distantFuture` returns +0.
        let ptr: *mut Object = unsafe { send(cls.as_object(), sel!(c"distantFuture"), ()) };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSDate distantFuture]"))
    }
}

impl NSRunLoop {
    pub fn main() -> Result<Id<NSRunLoop>, Error> {
        let cls = ClassRef::get(c"NSRunLoop")?;
        // SAFETY: `+mainRunLoop` returns the +0 main run loop.
        let ptr: *mut Object = unsafe { send(cls.as_object(), sel!(c"mainRunLoop"), ()) };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSRunLoop mainRunLoop]"))
    }

    /// Adds `timer` in the common modes, so it also fires during live
    /// resize and menu tracking.
    pub fn add_common(&self, timer: &NSTimer) {
        // SAFETY: `-addTimer:forMode:` takes (NSTimer *, NSRunLoopMode);
        // `NSRunLoopCommonModes` is an immutable global string.
        unsafe {
            send::<_, ()>(
                self.as_object(),
                sel!(c"addTimer:forMode:"),
                (timer.as_object(), ffi::NSRunLoopCommonModes),
            )
        }
    }
}

impl NSTimer {
    /// A repeating timer that sends `action` to `target` every `interval`
    /// seconds once added to a run loop. The timer retains `target` until
    /// it is invalidated.
    ///
    /// # Safety
    /// `target` is a live object whose `action` takes one object argument
    /// (the timer) and returns void.
    pub unsafe fn repeating(interval: f64, target: *mut Object, action: Sel) -> Result<Id<NSTimer>, Error> {
        let cls = ClassRef::get(c"NSTimer")?;
        // SAFETY: `+timerWithTimeInterval:target:selector:userInfo:repeats:`
        // takes (NSTimeInterval, id, SEL, id nullable, BOOL) and returns +0;
        // the caller vouches for `target` and `action`.
        let ptr: *mut Object = unsafe {
            send(
                cls.as_object(),
                sel!(c"timerWithTimeInterval:target:selector:userInfo:repeats:"),
                (interval, target, action, nil(), to_bool(true)),
            )
        };
        // SAFETY: nil or live.
        unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[NSTimer timerWithTimeInterval:…]"))
    }

    /// The next time the timer fires.
    pub fn set_fire_date(&self, date: &NSDate) {
        // SAFETY: `-setFireDate:` takes an NSDate.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"setFireDate:"), (date.as_object(),)) }
    }

    pub fn invalidate(&self) {
        // SAFETY: `-invalidate` takes nothing; it releases the target.
        unsafe { send::<_, ()>(self.as_object(), sel!(c"invalidate"), ()) }
    }
}
