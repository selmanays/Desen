//! Quartz: the orientation of the layer a view shows frames in, CGImages
//! (for cursors), and what a smoke run reads back. Frames go to the layer
//! through [`super::surface`].

use std::ffi::c_void;

use super::ffi::{self, BOOL, CFTypeRef, Object};
use super::objc::{ClassRef, Error, bool_of, sel, send};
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

/// Pins the contents to the top-left corner on screen. A layer whose
/// geometry its view flips reports `contentsAreFlipped`: the frame's
/// first row then belongs at the layer's bottom edge in its own
/// coordinates, which is the top on screen.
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

/// Commits the current Core Animation transaction now, as the end of the
/// run loop's pass would: for measuring what presenting costs.
pub fn flush() {
    let Ok(transaction) = ClassRef::get(c"CATransaction") else { return };
    // SAFETY: `+flush` takes nothing; main thread.
    unsafe { send::<_, ()>(transaction.as_object(), sel!(c"flush"), ()) }
}

/// How the layer's contents hold their pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// A CGImage.
    Image { bits_per_component: usize, bits_per_pixel: usize, bytes_per_row: usize, bitmap_info: u32 },
    /// An IOSurface of this pixel format.
    Surface { pixel_format: u32 },
}

/// What the layer shows, as Quartz sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub width: usize,
    pub height: usize,
    pub format: Format,
    pub srgb: bool,
    pub contents_scale: f64,
    /// Premultiplied RGBA8 rows, top row first.
    pub bytes: Vec<u8>,
}

/// Reads back `layer`'s contents, a CGImage or an IOSurface; `None`
/// without either.
///
/// # Safety
/// `layer` is a live CALayer whose contents, if any, are a CGImage or an
/// IOSurface; main thread.
pub unsafe fn shown(layer: *mut Object) -> Option<Shown> {
    // SAFETY: `-contents` returns a +0 id or nil; `-contentsScale` returns
    // CGFloat. The getters take the image; Copy calls return +1 references
    // that `Cf` releases.
    unsafe {
        let contents: *mut Object = send(layer, sel!(c"contents"), ());
        if contents.is_null() {
            return None;
        }
        let contents_scale: f64 = send(layer, sel!(c"contentsScale"), ());
        let contents: CFTypeRef = contents.cast_const().cast();
        if super::surface::is_surface(contents) {
            let (width, height, pixel_format, srgb, bytes) = super::surface::read_contents(contents)?;
            return Some(Shown {
                width,
                height,
                format: Format::Surface { pixel_format },
                srgb,
                contents_scale,
                bytes,
            });
        }
        let image = contents;
        let name = Cf::from_owned(ffi::CGColorSpaceCopyName(ffi::CGImageGetColorSpace(image)));
        let srgb = name.is_some_and(|n| ffi::CFEqual(n.as_ptr(), ffi::kCGColorSpaceSRGB) != 0);
        let data = Cf::from_owned(ffi::CGDataProviderCopyData(ffi::CGImageGetDataProvider(image)))?;
        let len = usize::try_from(ffi::CFDataGetLength(data.as_ptr())).ok()?;
        let bytes = std::slice::from_raw_parts(ffi::CFDataGetBytePtr(data.as_ptr()), len).to_vec();
        Some(Shown {
            width: ffi::CGImageGetWidth(image),
            height: ffi::CGImageGetHeight(image),
            format: Format::Image {
                bits_per_component: ffi::CGImageGetBitsPerComponent(image),
                bits_per_pixel: ffi::CGImageGetBitsPerPixel(image),
                bytes_per_row: ffi::CGImageGetBytesPerRow(image),
                bitmap_info: ffi::CGImageGetBitmapInfo(image),
            },
            srgb,
            contents_scale,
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
