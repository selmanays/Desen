//! Frames on screen through reused IOSurfaces ([`crate::present`]): each
//! frame copies its damage, as BGRA, into a buffer the window server is
//! not reading, and the layer shows that buffer. Nothing is copied whole
//! but a new size, and Core Animation takes the buffer as it is, without
//! a copy of its own.

use std::ffi::c_void;

use desen_frame::Size;
use desen_shell::pixels::PixelRect;

use super::ffi::{self, CFTypeRef, Object};
use super::objc::{ClassRef, Error, sel, send, to_bool};
use super::quartz::Cf;
use crate::present::{Copy, DamagePlan, MAX_BUFFERS, copy_bgra, read_bgra};

/// `'BGRA'`: 8 bits per channel, blue first in memory, premultiplied.
pub const PIXEL_FORMAT_BGRA: u32 = u32::from_be_bytes(*b"BGRA");
/// `kIOSurfaceLockReadOnly`.
const LOCK_READ_ONLY: u32 = 1;
/// `kCFNumberSInt32Type`, `kCFNumberSInt64Type`.
const NUMBER_I32: isize = 3;
const NUMBER_I64: isize = 4;

/// One IOSurface of the frame's size, tagged sRGB.
pub struct Surface {
    surface: Cf,
    width: usize,
    height: usize,
}

/// A number for a property dictionary.
fn number_i64(value: i64) -> Option<Cf> {
    // SAFETY: `CFNumberCreate` reads one `SInt64` at the pointer and
    // returns +1 or NULL.
    unsafe {
        Cf::from_owned(ffi::CFNumberCreate(std::ptr::null(), NUMBER_I64, (&raw const value).cast::<c_void>()))
    }
}

fn number_i32(value: i32) -> Option<Cf> {
    // SAFETY: as above, one `SInt32`.
    unsafe {
        Cf::from_owned(ffi::CFNumberCreate(std::ptr::null(), NUMBER_I32, (&raw const value).cast::<c_void>()))
    }
}

impl Surface {
    /// A new surface of `width` × `height` px.
    pub fn new(width: usize, height: usize) -> Result<Surface, Error> {
        let fail = || Error::Nil("IOSurfaceCreate");
        let w = number_i64(i64::try_from(width).map_err(|_| fail())?).ok_or_else(fail)?;
        let h = number_i64(i64::try_from(height).map_err(|_| fail())?).ok_or_else(fail)?;
        let bytes = number_i64(4).ok_or_else(fail)?;
        let format = number_i32(PIXEL_FORMAT_BGRA as i32).ok_or_else(fail)?;
        // SAFETY: the keys are immutable global CFStrings; the values live
        // until the end of this function; `CFDictionaryCreate` retains both
        // with the CFType callbacks and returns +1 or NULL. `IOSurfaceCreate`
        // takes the dictionary and returns +1 or NULL.
        let surface = unsafe {
            let keys = [
                ffi::kIOSurfaceWidth,
                ffi::kIOSurfaceHeight,
                ffi::kIOSurfaceBytesPerElement,
                ffi::kIOSurfacePixelFormat,
            ];
            let values = [w.as_ptr(), h.as_ptr(), bytes.as_ptr(), format.as_ptr()];
            let properties = Cf::from_owned(ffi::CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                keys.len() as isize,
                &raw const ffi::kCFTypeDictionaryKeyCallBacks,
                &raw const ffi::kCFTypeDictionaryValueCallBacks,
            ))
            .ok_or_else(fail)?;
            Cf::from_owned(ffi::IOSurfaceCreate(properties.as_ptr())).ok_or_else(fail)?
        };
        // The window server matches the colors from sRGB, as it does for a
        // CGImage in sRGB.
        // SAFETY: kCGColorSpaceSRGB is an immutable global CFString; the
        // Create and Copy calls return +1 or NULL; `IOSurfaceSetValue`
        // retains the value.
        unsafe {
            if let Some(space) = Cf::from_owned(ffi::CGColorSpaceCreateWithName(ffi::kCGColorSpaceSRGB))
                && let Some(list) = Cf::from_owned(ffi::CGColorSpaceCopyPropertyList(space.as_ptr()))
            {
                ffi::IOSurfaceSetValue(surface.as_ptr(), ffi::kIOSurfaceColorSpace, list.as_ptr());
            }
        }
        Ok(Surface { surface, width, height })
    }

    /// Whether the window server still reads it.
    pub fn in_use(&self) -> bool {
        // SAFETY: the surface is live.
        unsafe { ffi::IOSurfaceIsInUse(self.surface.as_ptr()) != 0 }
    }

    /// Runs `f` on the surface's bytes and row length, locked.
    fn locked<R>(&self, read_only: bool, f: impl FnOnce(&mut [u8], usize) -> R) -> Option<R> {
        let options = if read_only { LOCK_READ_ONLY } else { 0 };
        // SAFETY: the surface is live; a lock that succeeded is unlocked
        // below with the same options.
        if unsafe { ffi::IOSurfaceLock(self.surface.as_ptr(), options, std::ptr::null_mut()) } != 0 {
            return None;
        }
        // SAFETY: while locked the base address points at `bytes_per_row *
        // height` bytes the surface owns and nothing else touches from this
        // process; the slice does not outlive the lock.
        let result = unsafe {
            let row = ffi::IOSurfaceGetBytesPerRow(self.surface.as_ptr());
            let base = ffi::IOSurfaceGetBaseAddress(self.surface.as_ptr()).cast::<u8>();
            (!base.is_null()).then(|| f(std::slice::from_raw_parts_mut(base, row * self.height), row))
        };
        // SAFETY: locked above with these options.
        unsafe { ffi::IOSurfaceUnlock(self.surface.as_ptr(), options, std::ptr::null_mut()) };
        result
    }

    /// Copies the rectangles of `pixels`, the frame's premultiplied RGBA8.
    pub fn copy(&self, pixels: &[u8], copy: &Copy) -> bool {
        let full = [PixelRect { x: 0, y: 0, width: self.width as u32, height: self.height as u32 }];
        let rects = match copy {
            Copy::Full => &full[..],
            Copy::Rects(rects) => &rects[..],
        };
        self.locked(false, |bytes, row| {
            for &rect in rects {
                copy_bgra(pixels, self.width, bytes, row, rect);
            }
        })
        .is_some()
    }

    /// The surface's pixels as premultiplied RGBA8 rows.
    pub fn read(&self) -> Option<Vec<u8>> {
        self.locked(true, |bytes, row| read_bgra(bytes, self.width, self.height, row)).flatten()
    }
}

/// The buffers a view shows its frames in.
#[derive(Default)]
pub struct Presenter {
    plan: DamagePlan,
    surfaces: Vec<Surface>,
    /// The buffer the layer shows.
    shown: Option<usize>,
}

impl Presenter {
    pub fn new() -> Presenter {
        Presenter::default()
    }

    /// Writes a frame into a buffer the window server is not reading: its
    /// `damage`, or all of it after a new size. Returns the buffer to
    /// show; no Objective-C is sent, so it may run while the session is
    /// borrowed.
    pub fn prepare(&mut self, pixels: &[u8], size: Size, damage: &[PixelRect]) -> Result<usize, Error> {
        let (width, height) = (size.width as usize, size.height as usize);
        if self.plan.frame((size.width, size.height), damage) {
            self.surfaces.clear();
            self.shown = None;
        }
        let surfaces = &self.surfaces;
        let index = match self.plan.choose(self.shown, |i| surfaces[i].in_use()) {
            Some(index) => index,
            None if self.surfaces.len() < MAX_BUFFERS => {
                self.surfaces.push(Surface::new(width, height)?);
                self.plan.add_buffer()
            }
            // Every buffer is busy: the one shown longest ago, whose frame
            // the window server has the least reason to still read.
            None => self.plan.choose(self.shown, |_| false).ok_or(Error::Nil("a free buffer"))?,
        };
        if !self.surfaces[index].copy(pixels, &self.plan.copy_for(index)) {
            return Err(Error::Nil("IOSurfaceLock"));
        }
        self.plan.filled(index);
        Ok(index)
    }

    /// Buffer `index`, retained, to show; it counts as shown from now on.
    pub fn take_shown(&mut self, index: usize) -> Option<Cf> {
        let surface = self.surfaces.get(index)?;
        self.shown = Some(index);
        // SAFETY: the surface is live; the new reference is the caller's.
        unsafe { Cf::from_owned(ffi::CFRetain(surface.surface.as_ptr())) }
    }

    /// How many buffers there are.
    pub fn buffers(&self) -> usize {
        self.surfaces.len()
    }
}

/// Shows `surface` in `layer` at `scale` (the frame's density), without
/// an implicit animation. Inside a live resize this joins the resize's
/// Core Animation transaction.
///
/// # Safety
/// `layer` is a live CALayer and `surface` a live IOSurface; main thread.
pub unsafe fn show(layer: *mut Object, surface: &Cf, scale: f64) -> Result<(), Error> {
    let transaction = ClassRef::get(c"CATransaction")?;
    let contents: *mut Object = surface.as_ptr().cast_mut().cast();
    // SAFETY: `+begin`, `+commit` take nothing; `+setDisableActions:` takes
    // BOOL; `-setContents:` takes an id (an IOSurface is one, and the layer
    // retains it); `-setContentsScale:` takes CGFloat.
    unsafe {
        send::<_, ()>(transaction.as_object(), sel!(c"begin"), ());
        send::<_, ()>(transaction.as_object(), sel!(c"setDisableActions:"), (to_bool(true),));
        send::<_, ()>(layer, sel!(c"setContents:"), (contents,));
        send::<_, ()>(layer, sel!(c"setContentsScale:"), (scale,));
        send::<_, ()>(transaction.as_object(), sel!(c"commit"), ());
    }
    Ok(())
}

/// Whether `contents` is an IOSurface.
///
/// # Safety
/// `contents` is a live CF object.
pub unsafe fn is_surface(contents: CFTypeRef) -> bool {
    // SAFETY: both take and return plain values; the object is live.
    unsafe { ffi::CFGetTypeID(contents) == ffi::IOSurfaceGetTypeID() }
}

/// The pixels, size, format and color space of an IOSurface a layer
/// shows: (width, height, pixel format, sRGB, RGBA8 rows).
///
/// # Safety
/// `contents` is a live IOSurface.
pub unsafe fn read_contents(contents: CFTypeRef) -> Option<(usize, usize, u32, bool, Vec<u8>)> {
    // SAFETY: the surface is live; the getters take it; the Copy call
    // returns +1 or NULL, which `Cf` releases.
    unsafe {
        let width = ffi::IOSurfaceGetWidth(contents);
        let height = ffi::IOSurfaceGetHeight(contents);
        let format = ffi::IOSurfaceGetPixelFormat(contents);
        let tagged = Cf::from_owned(ffi::IOSurfaceCopyValue(contents, ffi::kIOSurfaceColorSpace));
        let space = Cf::from_owned(ffi::CGColorSpaceCreateWithName(ffi::kCGColorSpaceSRGB));
        let expected =
            space.and_then(|space| Cf::from_owned(ffi::CGColorSpaceCopyPropertyList(space.as_ptr())));
        let srgb = match (tagged, expected) {
            (Some(tagged), Some(expected)) => ffi::CFEqual(tagged.as_ptr(), expected.as_ptr()) != 0,
            _ => false,
        };
        if ffi::IOSurfaceLock(contents, LOCK_READ_ONLY, std::ptr::null_mut()) != 0 {
            return None;
        }
        let row = ffi::IOSurfaceGetBytesPerRow(contents);
        let base = ffi::IOSurfaceGetBaseAddress(contents).cast::<u8>();
        let pixels = (!base.is_null())
            .then(|| read_bgra(std::slice::from_raw_parts(base, row * height), width, height, row))
            .flatten();
        ffi::IOSurfaceUnlock(contents, LOCK_READ_ONLY, std::ptr::null_mut());
        Some((width, height, format, srgb, pixels?))
    }
}
