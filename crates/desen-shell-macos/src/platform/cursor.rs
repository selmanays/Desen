//! `cursor` requests as `NSCursor`s (09 §5.8): AppKit's own cursors, the
//! core's images, and a blank cursor for `hidden`.

use desen_shell::host::CursorBitmap;

use super::ffi::{BOOL, Object};
use super::objc::{ClassRef, Error, Id, NSPoint, NSSize, bool_of, sel, send};
use super::quartz;
use crate::cursors::{Edge, Native, image_points};

/// Whether this macOS has macOS 15's cursors.
pub fn has_macos15_cursors() -> bool {
    let Ok(cls) = ClassRef::get(c"NSCursor") else { return false };
    // SAFETY: `+respondsToSelector:` takes a SEL and returns BOOL.
    bool_of(unsafe {
        send::<_, BOOL>(cls.as_object(), sel!(c"respondsToSelector:"), (sel!(c"zoomInCursor"),))
    })
}

/// `NSCursorFrameResizePosition`s.
fn position(edge: Edge) -> usize {
    const TOP: usize = 1;
    const LEFT: usize = 1 << 1;
    const BOTTOM: usize = 1 << 2;
    const RIGHT: usize = 1 << 3;
    match edge {
        Edge::Right => RIGHT,
        Edge::Bottom => BOTTOM,
        Edge::TopLeft => TOP | LEFT,
        Edge::TopRight => TOP | RIGHT,
    }
}

/// `NSCursorFrameResizeDirectionsAll`.
const ALL_DIRECTIONS: usize = 3;

/// The `NSCursor` of a native cursor.
pub fn native_cursor(native: Native) -> Result<Id<Object>, Error> {
    let cls = ClassRef::get(c"NSCursor")?;
    let getter = match native {
        Native::Arrow => sel!(c"arrowCursor"),
        Native::PointingHand => sel!(c"pointingHandCursor"),
        Native::IBeam => sel!(c"IBeamCursor"),
        Native::IBeamVertical => sel!(c"IBeamCursorForVerticalLayout"),
        Native::Crosshair => sel!(c"crosshairCursor"),
        Native::OpenHand => sel!(c"openHandCursor"),
        Native::ClosedHand => sel!(c"closedHandCursor"),
        Native::NotAllowed => sel!(c"operationNotAllowedCursor"),
        Native::ContextualMenu => sel!(c"contextualMenuCursor"),
        Native::DragCopy => sel!(c"dragCopyCursor"),
        Native::DragLink => sel!(c"dragLinkCursor"),
        Native::ZoomIn => sel!(c"zoomInCursor"),
        Native::ZoomOut => sel!(c"zoomOutCursor"),
        Native::ResizeLeftRight => sel!(c"resizeLeftRightCursor"),
        Native::ResizeUpDown => sel!(c"resizeUpDownCursor"),
        Native::ColumnResize => sel!(c"columnResizeCursor"),
        Native::RowResize => sel!(c"rowResizeCursor"),
        Native::FrameResize(edge) => {
            // SAFETY: `+frameResizeCursorFromPosition:inDirections:`
            // (macOS 15; `native` offers it only there) takes
            // (NSCursorFrameResizePosition, NSCursorFrameResizeDirections)
            // and returns a +0 NSCursor.
            let ptr: *mut Object = unsafe {
                send(
                    cls.as_object(),
                    sel!(c"frameResizeCursorFromPosition:inDirections:"),
                    (position(edge), ALL_DIRECTIONS),
                )
            };
            // SAFETY: nil or live.
            return unsafe { Id::retain(ptr) }
                .ok_or(Error::Nil("+[NSCursor frameResizeCursorFromPosition:…]"));
        }
        Native::Hidden => return blank_cursor(),
    };
    // SAFETY: each getter is an NSCursor class property that takes nothing
    // and returns a +0 NSCursor; the macOS 15 ones are offered only there.
    let ptr: *mut Object = unsafe { send(cls.as_object(), getter, ()) };
    // SAFETY: nil or live.
    unsafe { Id::retain(ptr) }.ok_or(Error::Nil("an NSCursor class property"))
}

/// A cursor that shows nothing: an image with no pictures.
fn blank_cursor() -> Result<Id<Object>, Error> {
    let image_cls = ClassRef::get(c"NSImage")?;
    // SAFETY: `+alloc` returns +1; `-initWithSize:` takes NSSize and
    // returns +1 or nil.
    let image = unsafe {
        let raw: *mut Object = send(image_cls.as_object(), sel!(c"alloc"), ());
        let image: *mut Object = send(raw, sel!(c"initWithSize:"), (NSSize { width: 16.0, height: 16.0 },));
        Id::from_owned(image).ok_or(Error::Nil("-[NSImage initWithSize:]"))?
    };
    cursor_from_image(&image, NSPoint::default())
}

/// An `NSCursor` showing `image` with its hotspot at `hotspot` points
/// from the image's top left.
fn cursor_from_image(image: &Id<Object>, hotspot: NSPoint) -> Result<Id<Object>, Error> {
    let cls = ClassRef::get(c"NSCursor")?;
    // SAFETY: `+alloc` returns +1; `-initWithImage:hotSpot:` takes
    // (NSImage *, NSPoint) and returns +1 or nil; the cursor retains the
    // image.
    unsafe {
        let raw: *mut Object = send(cls.as_object(), sel!(c"alloc"), ());
        let cursor: *mut Object = send(raw, sel!(c"initWithImage:hotSpot:"), (image.as_ptr(), hotspot));
        Id::from_owned(cursor).ok_or(Error::Nil("-[NSCursor initWithImage:hotSpot:]"))
    }
}

/// The `NSCursor` of an image the core drew at `density` (09 §5.8 item
/// 2): premultiplied RGBA8 in device px, shown at its size in points.
pub fn image_cursor(image: &CursorBitmap, density: f64) -> Result<Id<Object>, Error> {
    let bitmap = &image.bitmap;
    let cg = quartz::cg_image_of(&bitmap.pixels, bitmap.width as usize, bitmap.height as usize)?;
    let ((width, height), (x, y)) =
        image_points(bitmap.width, bitmap.height, (image.hotspot.x, image.hotspot.y), density);
    let image_cls = ClassRef::get(c"NSImage")?;
    // SAFETY: `+alloc` returns +1; `-initWithCGImage:size:` takes
    // (CGImageRef, NSSize), retains the image and returns +1 or nil.
    let ns_image = unsafe {
        let raw: *mut Object = send(image_cls.as_object(), sel!(c"alloc"), ());
        let ns: *mut Object = send(
            raw,
            sel!(c"initWithCGImage:size:"),
            (cg.as_ptr().cast_mut().cast::<Object>(), NSSize { width, height }),
        );
        Id::from_owned(ns).ok_or(Error::Nil("-[NSImage initWithCGImage:size:]"))?
    };
    cursor_from_image(&ns_image, NSPoint { x, y })
}

/// Makes `cursor` the one the pointer shows.
pub fn set(cursor: &Id<Object>) {
    // SAFETY: `-[NSCursor set]` takes nothing; main thread.
    unsafe { send::<_, ()>(cursor.as_ptr(), sel!(c"set"), ()) }
}
