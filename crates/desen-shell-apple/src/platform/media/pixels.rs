//! Owned real CVPixelBuffer frames cross directly into renderer pixels.
//! No core message, synthetic frame or guessed media dimensions are made.
use super::super::ffi::BOOL;
use super::super::{
    ffi,
    objc::{ClassRef, Error, Id, bool_of, sel, send, to_bool},
};
use super::seek::Lifetime;
use super::time::{CMTime, TimeOut};
use desen_frame::ImageResource;
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::Ordering;
type Obj = *mut ffi::Object;
const BGRA: u32 = 0x42475241;
pub struct VideoFrame {
    pub image: ImageResource,
    pub presentation_ms: f64,
    lifetime: Arc<Lifetime>,
    revision: u64,
}
impl VideoFrame {
    pub fn current(&self) -> bool {
        !self.lifetime.closed.load(Ordering::Acquire)
            && self.lifetime.revision.load(Ordering::Acquire) == self.revision
    }
}
struct Buffer(*mut c_void);
impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: Buffer owns the non-null +1 CVPixelBuffer returned by copyPixelBufferForItemTime; this Drop consumes
        // that receipt exactly once after every Locked borrow ends.
        unsafe {
            ffi::CVBufferRelease(self.0);
        }
    }
}
struct Locked<'a>(&'a Buffer);
impl Drop for Locked<'_> {
    fn drop(&mut self) {
        // SAFETY: Locked is created only after a successful read-only base-address lock and borrows Buffer; unlock once
        // with the same read-only flag before Buffer releases it.
        unsafe {
            ffi::CVPixelBufferUnlockBaseAddress(self.0.0, 1);
        }
    }
}
pub(crate) fn output() -> Result<Id<ffi::Object>, Error> {
    let number_class = ClassRef::get(c"NSNumber")?;
    let dictionary_class = ClassRef::get(c"NSDictionary")?;
    // SAFETY: OSType kCVPixelFormatType_32BGRA from the installed SDK; this
    // is a pixel-layout request, never a fixed image size or invented data.
    let number: Obj = unsafe { send(number_class.as_object(), sel!(c"numberWithUnsignedInt:"), (BGRA,)) };
    // SAFETY: the live NSNumber and SDK pixel-format NSString key are object arguments to NSDictionary
    // dictionaryWithObject:forKey:; the +0 dictionary stays in the current pool through output initialization.
    let attributes: Obj = unsafe {
        send(
            dictionary_class.as_object(),
            sel!(c"dictionaryWithObject:forKey:"),
            (number, ffi::kCVPixelBufferPixelFormatTypeKey.cast_mut().cast::<ffi::Object>()),
        )
    };
    let class = ClassRef::get(c"AVPlayerItemVideoOutput")?;
    // SAFETY: AVPlayerItemVideoOutput alloc returns the +1 receiver for the matching pixel-buffer-attributes
    // initializer below.
    let allocated: Obj = unsafe { send(class.as_object(), sel!(c"alloc"), ()) };
    // SAFETY: allocated is the matching alloc receipt and attributes is a live NSDictionary;
    // initWithPixelBufferAttributes: returns the +1 initialized output owned by Id.
    let output: Id<ffi::Object> =
        unsafe { Id::from_owned(send(allocated, sel!(c"initWithPixelBufferAttributes:"), (attributes,))) }
            .ok_or(Error::Nil("AVPlayerItemVideoOutput"))?;
    // SAFETY: this live output's setter takes the SDK BOOL. The renderer
    // presents these video samples itself, instead of AVPlayer rendering.
    unsafe {
        send::<_, ()>(output.as_ptr(), sel!(c"setSuppressesPlayerRendering:"), (to_bool(true),));
    }
    Ok(output)
}
pub(crate) fn copy(
    output: Obj,
    time: CMTime,
    id: u64,
    lifetime: Arc<Lifetime>,
) -> Result<Option<VideoFrame>, Error> {
    if lifetime.closed.load(Ordering::Acquire) {
        return Ok(None);
    }
    let revision = lifetime.revision.load(Ordering::Acquire);
    // SAFETY: exact AVPlayerItemVideoOutput methods take actual CMTime by value.
    if !bool_of(unsafe { send::<_, BOOL>(output, sel!(c"hasNewPixelBufferForItemTime:"), (time,)) }) {
        return Ok(None);
    }
    let mut display = CMTime::default();
    // SAFETY: the live AVPlayerItemVideoOutput copy selector takes CMTime and a writable CMTime out-pointer with exact
    // ABI; display remains valid for the call and the returned non-null pixel buffer is +1.
    let raw: *mut c_void = unsafe {
        send(
            output,
            sel!(c"copyPixelBufferForItemTime:itemTimeForDisplay:"),
            (time, TimeOut(&raw mut display)),
        )
    };
    if raw.is_null() {
        return Ok(None);
    }
    let buffer = Buffer(raw);
    let presentation_ms = display
        .milliseconds()
        .ok_or(Error::Unavailable("native media frame has no numeric presentation time"))?;
    // SAFETY: raw is the non-null owned CVPixelBuffer; these metadata getters take that buffer and return size_t/OSType
    // values, without dereferencing its pixel memory.
    let (width, height, row, format, data_size) = unsafe {
        (
            ffi::CVPixelBufferGetWidth(raw),
            ffi::CVPixelBufferGetHeight(raw),
            ffi::CVPixelBufferGetBytesPerRow(raw),
            ffi::CVPixelBufferGetPixelFormatType(raw),
            ffi::CVPixelBufferGetDataSize(raw),
        )
    };
    let width_u32 =
        u32::try_from(width).map_err(|_| Error::Unavailable("video width exceeds renderer coordinates"))?;
    let height_u32 =
        u32::try_from(height).map_err(|_| Error::Unavailable("video height exceeds renderer coordinates"))?;
    let stride = width.checked_mul(4).ok_or(Error::Unavailable("video row overflow"))?;
    let bytes = stride.checked_mul(height).ok_or(Error::Unavailable("video frame overflow"))?;
    if width == 0
        || height == 0
        || format != BGRA
        || row < stride
        || row.checked_mul(height).is_none_or(|size| size > data_size || size > isize::MAX as usize)
    {
        return Err(Error::Unavailable("unsupported native video buffer layout"));
    }
    // SAFETY: raw remains owned by Buffer; flag1 is the SDK read-only lock, and Locked is installed only after this
    // exact lock succeeds.
    if unsafe { ffi::CVPixelBufferLockBaseAddress(raw, 1) } != 0 {
        return Err(Error::Unavailable("native video buffer lock"));
    }
    let _locked = Locked(&buffer);
    // SAFETY: raw is retained and successfully read-only locked by Locked; the returned base address is checked
    // non-null before forming bounded row slices.
    let base = unsafe { ffi::CVPixelBufferGetBaseAddress(raw) }.cast::<u8>();
    if base.is_null() {
        return Err(Error::Nil("native video buffer bytes"));
    }
    // SAFETY: the retained CVBuffer owns its nullable alpha-mode attachment; the SDK key has static CFString lifetime
    // and a null attachment-mode output is permitted.
    let alpha_mode = unsafe {
        ffi::CVBufferGetAttachment(raw, ffi::kCVImageBufferAlphaChannelModeKey, std::ptr::null_mut())
    };
    let premultiplied = !alpha_mode.is_null()
        // SAFETY: alpha_mode was checked non-null and remains retained by Buffer; CFEqual compares it with the SDK
        // static premultiplied CFString and returns Boolean.
        && unsafe { ffi::CFEqual(alpha_mode, ffi::kCVImageBufferAlphaChannelMode_PremultipliedAlpha) } != 0;
    let straight = !alpha_mode.is_null()
        // SAFETY: alpha_mode was checked non-null and is borrowed from the retained Buffer; the SDK straight-alpha
        // CFString has static lifetime and CFEqual uses CF object-pointer arguments.
        && unsafe { ffi::CFEqual(alpha_mode, ffi::kCVImageBufferAlphaChannelMode_StraightAlpha) } != 0;
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(bytes).map_err(|_| Error::Unavailable("video pixel allocation"))?;
    for y in 0..height {
        // SAFETY: locked nonplanar BGRA buffer reports row*height storage;
        // each copied row uses only width*4 initialized bytes, excluding pad.
        let source = unsafe { std::slice::from_raw_parts(base.add(y * row), stride) };
        for bgra in source.chunks_exact(4) {
            let alpha = bgra[3];
            if alpha != 255 && !premultiplied && !straight {
                return Err(Error::Unavailable("native video alpha association is unspecified"));
            }
            let channel = |value: u8| {
                if straight { ((u16::from(value) * u16::from(alpha) + 127) / 255) as u8 } else { value }
            };
            pixels.extend_from_slice(&[channel(bgra[2]), channel(bgra[1]), channel(bgra[0]), alpha]);
        }
    }
    if lifetime.closed.load(Ordering::Acquire) {
        return Ok(None);
    }
    Ok(Some(VideoFrame {
        image: ImageResource { id, width: width_u32, height: height_u32, pixels },
        presentation_ms,
        lifetime,
        revision,
    }))
}
