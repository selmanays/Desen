//! Quartz as the macOS shell uses it: the shared half
//! (`desen_shell_apple::platform::quartz`), the layer a `DesenView` hosts
//! and the scroll events the smoke run makes.

pub use desen_shell_apple::platform::quartz::*;

use super::ffi::{self, CGPoint, Object};
use super::objc::{ClassRef, Error, Id, sel, send, to_bool};

/// Gives a layer-hosting `view` its own `CALayer`: `setLayer:` comes
/// before `setWantsLayer:`, so AppKit leaves the layer's contents to us.
/// Returns the layer, retained for the caller (the view retains it too).
///
/// The view is flipped, so AppKit flips the layer's geometry; the layer
/// then reports `contentsAreFlipped` and the frame's first row belongs at
/// the layer's bottom edge in its own coordinates, which is the top on
/// screen. The gravity pins the image there ([`orient`]), and nearest filtering keeps
/// device pixels sharp while a new size waits for its frame.
///
/// # Safety
/// `view` is a live NSView and the caller is on the main thread.
pub unsafe fn host_layer(view: *mut Object) -> Result<Id<Object>, Error> {
    let cls = ClassRef::get(c"CALayer")?;
    // SAFETY: `+layer` returns a +0 CALayer, which `Id::retain` retains;
    // `-setLayer:` takes a CALayer (retained by the view) and
    // `-setWantsLayer:` a BOOL.
    unsafe {
        let layer: *mut Object = send(cls.as_object(), sel!(c"layer"), ());
        let layer = Id::retain(layer).ok_or(Error::Nil("+[CALayer layer]"))?;
        let layer_ptr = layer.as_ptr();
        send::<_, ()>(view, sel!(c"setLayer:"), (layer_ptr,));
        send::<_, ()>(view, sel!(c"setWantsLayer:"), (to_bool(true),));
        orient(layer_ptr);
        // SAFETY: the two filter names are immutable global strings.
        send::<_, ()>(layer_ptr, sel!(c"setMagnificationFilter:"), (ffi::kCAFilterNearest,));
        send::<_, ()>(layer_ptr, sel!(c"setMinificationFilter:"), (ffi::kCAFilterNearest,));
        Ok(layer)
    }
}

/// `CGScrollPhase` values (not `NSEventPhase`'s).
pub const CG_SCROLL_BEGAN: i64 = 1;
pub const CG_SCROLL_CHANGED: i64 = 2;
pub const CG_SCROLL_ENDED: i64 = 4;
/// `CGMomentumScrollPhase` values.
pub const CG_MOMENTUM_BEGIN: i64 = 1;
pub const CG_MOMENTUM_CONTINUE: i64 = 2;
pub const CG_MOMENTUM_END: i64 = 3;

const SCROLL_UNIT_PIXEL: u32 = 0;
const SCROLL_UNIT_LINE: u32 = 1;
const FIELD_IS_CONTINUOUS: u32 = 88;
const FIELD_SCROLL_PHASE: u32 = 99;
const FIELD_MOMENTUM_PHASE: u32 = 123;

/// A scroll-wheel event at `global` (display coordinates, top-left
/// origin): a wheel notch of `dy` lines, or a trackpad movement of `dy` px
/// with its gesture phase and momentum phase.
pub fn scroll_event(global: CGPoint, dy: i32, trackpad: bool, phase: i64, momentum: i64) -> Option<Cf> {
    let unit = if trackpad { SCROLL_UNIT_PIXEL } else { SCROLL_UNIT_LINE };
    // SAFETY: a NULL source is allowed; `CGEventCreateScrollWheelEvent2`
    // is the non-variadic form and returns +1 or NULL. The setters take a
    // live event.
    unsafe {
        let event = Cf::from_owned(ffi::CGEventCreateScrollWheelEvent2(std::ptr::null(), unit, 1, dy, 0, 0))?;
        ffi::CGEventSetLocation(event.as_ptr(), global);
        if trackpad {
            ffi::CGEventSetIntegerValueField(event.as_ptr(), FIELD_IS_CONTINUOUS, 1);
            ffi::CGEventSetIntegerValueField(event.as_ptr(), FIELD_SCROLL_PHASE, phase);
            ffi::CGEventSetIntegerValueField(event.as_ptr(), FIELD_MOMENTUM_PHASE, momentum);
        }
        Some(event)
    }
}
