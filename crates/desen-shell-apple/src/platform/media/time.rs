//! CoreMedia's actual rational timestamp ABI, including nonnumeric states.
use super::super::{ffi, objc::Encode};
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CMTime {
    pub value: i64,
    pub timescale: i32,
    pub flags: u32,
    pub epoch: i64,
}
// SAFETY: CMTime.h declares int64,int32,uint32,int64; its 24-byte x86_64
// return uses stret. No float or platform-dependent typedef is substituted.
unsafe impl Encode for CMTime {
    const ENCODING: &'static str = "{?=qiIq}";
    const STRET: bool = true;
}
impl CMTime {
    pub(crate) fn milliseconds(self) -> Option<f64> {
        if self.flags & 0x1d != 1 || self.timescale <= 0 {
            return None;
        }
        // SAFETY: the value is a real numeric CoreMedia timestamp.
        let ms = unsafe { ffi::CMTimeGetSeconds(self) } * 1000.0;
        (ms.is_finite() && ms >= 0.0).then_some(ms)
    }
    pub(crate) fn from_milliseconds(ms: f64) -> Option<Self> {
        if !ms.is_finite() || ms < 0.0 {
            return None;
        }
        // The interface expresses milliseconds, including fractional values;
        // a 1 GHz preferred scale preserves native submillisecond seeks.
        // SAFETY: finite nonnegative milliseconds are converted to seconds; CoreMedia takes Float64 and int32 timescale
        // and returns the exact repr(C) CMTime by value.
        let time = unsafe { ffi::CMTimeMakeWithSeconds(ms / 1000.0, 1_000_000_000) };
        time.milliseconds().map(|_| time)
    }
}
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(crate) struct TimeOut(pub *mut CMTime);
// SAFETY: a writable CMTime pointer, not a time passed by value.
unsafe impl Encode for TimeOut {
    const ENCODING: &'static str = "^{?=qiIq}";
}
