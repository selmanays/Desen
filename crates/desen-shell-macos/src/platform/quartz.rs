//! Quartz: the layer a `DesenView` hosts and the frame images it shows,
//! plus what the smoke run reads back and the scroll events it makes.

use std::ffi::c_void;

use super::ffi::{self, BOOL, CFTypeRef, CGPoint, Object};
use super::objc::{ClassRef, Error, Id, bool_of, sel, send, to_bool};
use crate::frame_bytes::{BITMAP_INFO, BITS_PER_COMPONENT, BITS_PER_PIXEL, FrameImage};

/// An owned Core Foundation reference (from a Create or Copy call),
/// released on drop.
pub struct Cf(CFTypeRef);

impl Cf {
    /// # Safety
    /// `ptr` is NULL or an owned (+1) Core Foundation reference.
    pub unsafe fn from_owned(ptr: CFTypeRef) -> Option<Cf> {
        (!ptr.is_null()).then_some(Cf(ptr))
    }

    pub fn as_ptr(&self) -> CFTypeRef {
        self.0
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: we own exactly one reference.
        unsafe { ffi::CFRelease(self.0) }
    }
}

/// Gives a layer-hosting `view` its own `CALayer`: `setLayer:` comes
/// before `setWantsLayer:`, so AppKit leaves the layer's contents to us.
/// Returns the layer, retained for the caller (the view retains it too).
///
/// The view is flipped, so AppKit flips the layer's geometry; the layer
/// then reports `contentsAreFlipped` and the frame's first row belongs at
/// the layer's bottom edge in its own coordinates, which is the top on
/// screen. The gravity pins the image there, and nearest filtering keeps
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

/// Pins the contents to the top-left corner on screen (see [`host_layer`]).
///
/// # Safety
/// `layer` is a live CALayer; main thread.
pub unsafe fn orient(layer: *mut Object) {
    // SAFETY: `-contentsAreFlipped` returns BOOL; `-setContentsGravity:`
    // takes one of the immutable gravity strings.
    unsafe {
        let flipped = bool_of(send::<_, BOOL>(layer, sel!(c"contentsAreFlipped"), ()));
        let gravity = if flipped { ffi::kCAGravityBottomLeft } else { ffi::kCAGravityTopLeft };
        send::<_, ()>(layer, sel!(c"setContentsGravity:"), (gravity,));
    }
}

/// Frees the pixels of an image Quartz no longer needs.
unsafe extern "C" fn release_pixels(info: *mut c_void, _data: *const c_void, _size: usize) {
    // SAFETY: `info` is the `Box<Box<[u8]>>` leaked in `cg_image`, released
    // exactly once by Core Graphics.
    drop(unsafe { Box::from_raw(info.cast::<Box<[u8]>>()) });
}

/// A `CGImage` that owns `image`'s bytes: premultiplied RGBA8 in sRGB.
fn cg_image(image: FrameImage) -> Result<Cf, Error> {
    let len = image.bytes.len();
    let boxed = Box::new(image.bytes);
    let data = boxed.as_ptr();
    let info = Box::into_raw(boxed);
    // SAFETY: `data` stays valid until `release_pixels` frees `info`, which
    // Core Graphics calls once; the heap bytes do not move with the box.
    let provider =
        unsafe { ffi::CGDataProviderCreateWithData(info.cast(), data.cast(), len, Some(release_pixels)) };
    // SAFETY: a Create call returns +1 or NULL.
    let Some(provider) = (unsafe { Cf::from_owned(provider) }) else {
        // SAFETY: Core Graphics did not take the buffer.
        drop(unsafe { Box::from_raw(info) });
        return Err(Error::Nil("CGDataProviderCreateWithData"));
    };
    // SAFETY: kCGColorSpaceSRGB is an immutable global CFString; the call
    // returns +1 or NULL.
    let space = unsafe { Cf::from_owned(ffi::CGColorSpaceCreateWithName(ffi::kCGColorSpaceSRGB)) }
        .ok_or(Error::Nil("CGColorSpaceCreateWithName"))?;
    // SAFETY: 8 bits per component, 32 per pixel, rows of `bytes_per_row`
    // bytes and `height` rows: exactly the provider's `len` bytes
    // (`FrameImage` checked it). The image retains the provider and space.
    let cg = unsafe {
        ffi::CGImageCreate(
            image.width,
            image.height,
            BITS_PER_COMPONENT,
            BITS_PER_PIXEL,
            image.bytes_per_row,
            space.as_ptr(),
            BITMAP_INFO,
            provider.as_ptr(),
            std::ptr::null(),
            false,
            0,
        )
    };
    // SAFETY: a Create call returns +1 or NULL.
    unsafe { Cf::from_owned(cg) }.ok_or(Error::Nil("CGImageCreate"))
}

/// A `CGImage` of `width` × `height` premultiplied RGBA8 pixels in sRGB.
pub fn cg_image_of(pixels: &[u8], width: usize, height: usize) -> Result<Cf, Error> {
    let size = desen_frame::Size {
        width: u32::try_from(width).map_err(|_| Error::Nil("an image size"))?,
        height: u32::try_from(height).map_err(|_| Error::Nil("an image size"))?,
    };
    let image = FrameImage::new(pixels, size, 1.0).ok_or(Error::Nil("an image of that size"))?;
    cg_image(image)
}

/// Shows `image` as `layer`'s contents at the density it was rendered at,
/// without an implicit animation. Inside a live resize this joins the
/// resize's Core Animation transaction.
///
/// # Safety
/// `layer` is a live CALayer; main thread.
pub unsafe fn present(layer: *mut Object, image: FrameImage) -> Result<(), Error> {
    let scale = image.scale;
    let cg = cg_image(image)?;
    let transaction = ClassRef::get(c"CATransaction")?;
    // SAFETY: `+begin`, `+commit` take nothing; `+setDisableActions:`
    // takes BOOL; `-setContents:` takes an id (a CGImageRef is a CF object
    // the layer retains); `-setContentsScale:` takes CGFloat.
    unsafe {
        send::<_, ()>(transaction.as_object(), sel!(c"begin"), ());
        send::<_, ()>(transaction.as_object(), sel!(c"setDisableActions:"), (to_bool(true),));
        send::<_, ()>(layer, sel!(c"setContents:"), (cg.as_ptr().cast_mut().cast::<Object>(),));
        send::<_, ()>(layer, sel!(c"setContentsScale:"), (scale,));
        send::<_, ()>(transaction.as_object(), sel!(c"commit"), ());
    }
    Ok(())
}

/// Commits the current Core Animation transaction now, as the end of the
/// run loop's pass would: for measuring what presenting costs.
pub fn flush() {
    let Ok(transaction) = ClassRef::get(c"CATransaction") else { return };
    // SAFETY: `+flush` takes nothing; main thread.
    unsafe { send::<_, ()>(transaction.as_object(), sel!(c"flush"), ()) }
}

/// What the layer shows, as Quartz sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub width: usize,
    pub height: usize,
    pub bits_per_component: usize,
    pub bits_per_pixel: usize,
    pub bytes_per_row: usize,
    pub bitmap_info: u32,
    pub srgb: bool,
    pub contents_scale: f64,
    pub bytes: Vec<u8>,
}

/// Reads back `layer`'s contents image; `None` without one.
///
/// # Safety
/// `layer` is a live CALayer whose contents, if any, are a CGImage; main
/// thread.
pub unsafe fn shown(layer: *mut Object) -> Option<Shown> {
    // SAFETY: `-contents` returns a +0 id (our CGImage) or nil;
    // `-contentsScale` returns CGFloat. The getters take the image; Copy
    // calls return +1 references that `Cf` releases.
    unsafe {
        let image: *mut Object = send(layer, sel!(c"contents"), ());
        if image.is_null() {
            return None;
        }
        let image: CFTypeRef = image.cast_const().cast();
        let name = Cf::from_owned(ffi::CGColorSpaceCopyName(ffi::CGImageGetColorSpace(image)));
        let srgb = name.is_some_and(|n| ffi::CFEqual(n.as_ptr(), ffi::kCGColorSpaceSRGB) != 0);
        let data = Cf::from_owned(ffi::CGDataProviderCopyData(ffi::CGImageGetDataProvider(image)))?;
        let len = usize::try_from(ffi::CFDataGetLength(data.as_ptr())).ok()?;
        let bytes = std::slice::from_raw_parts(ffi::CFDataGetBytePtr(data.as_ptr()), len).to_vec();
        Some(Shown {
            width: ffi::CGImageGetWidth(image),
            height: ffi::CGImageGetHeight(image),
            bits_per_component: ffi::CGImageGetBitsPerComponent(image),
            bits_per_pixel: ffi::CGImageGetBitsPerPixel(image),
            bytes_per_row: ffi::CGImageGetBytesPerRow(image),
            bitmap_info: ffi::CGImageGetBitmapInfo(image),
            srgb,
            contents_scale: send(layer, sel!(c"contentsScale"), ()),
            bytes,
        })
    }
}

/// Renders `layer` and everything under it, the way the window server
/// composes it, into a `width` × `height` px sRGB bitmap drawn at `scale`
/// px per point. Returns premultiplied RGBA8 rows, top row first.
///
/// # Safety
/// `layer` is a live CALayer; main thread.
pub unsafe fn render(layer: *mut Object, width: usize, height: usize, scale: f64) -> Option<Vec<u8>> {
    let mut pixels = vec![0u8; width.checked_mul(height)?.checked_mul(4)?];
    // SAFETY: the bitmap context draws into `pixels`, which outlives it
    // (the context is released at the end of this block); its layout is
    // `width * 4` bytes per row, `height` rows. `-renderInContext:` takes a
    // CGContextRef.
    unsafe {
        let space = Cf::from_owned(ffi::CGColorSpaceCreateWithName(ffi::kCGColorSpaceSRGB))?;
        let context = Cf::from_owned(ffi::CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width,
            height,
            BITS_PER_COMPONENT,
            width * 4,
            space.as_ptr(),
            BITMAP_INFO,
        ))?;
        ffi::CGContextScaleCTM(context.as_ptr(), scale, scale);
        send::<_, ()>(layer, sel!(c"renderInContext:"), (context.as_ptr().cast_mut(),));
    }
    Some(pixels)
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
