//! What the kernel gives every Apple platform's shell.

use super::ffi;
use super::objc::Error;

/// A launch seed from the kernel's random source (09 §4.3 item 1).
pub fn fresh_seed() -> Result<u64, Error> {
    let mut bytes = [0u8; 8];
    // SAFETY: `getentropy` writes exactly `bytes.len()` ≤ 256 bytes into
    // the buffer.
    let status = unsafe { ffi::getentropy(bytes.as_mut_ptr().cast(), bytes.len()) };
    if status != 0 {
        return Err(Error::Unavailable("getentropy"));
    }
    Ok(u64::from_le_bytes(bytes))
}
