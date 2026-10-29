//! Immutable decoded rasters and zero-dependency format validation.
use crate::base::memory::{Allocation, Memory};
use crate::base::sha256::{Digest, sha256};
use std::rc::Rc;
mod inflate;
mod jpeg;
mod png;

/// The shared encoded input bound already used by file/network replies.
pub(crate) const MAX_ENCODED_BYTES: usize = crate::binding::RESPONSE_SIZE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    MissingBytes,
    Malformed,
    Unsupported,
    Limit,
    Variant,
}

#[derive(Debug)]
pub struct Pixels {
    pub(crate) key: Digest,
    pub width: u32,
    pub height: u32,
    pub(crate) pixels: Vec<u8>,
    _allocation: Allocation,
}
impl PartialEq for Pixels {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && self.width == other.width
            && self.height == other.height
            && self.pixels == other.pixels
    }
}
impl Pixels {
    pub fn rgba(&self) -> &[u8] {
        &self.pixels
    }
    pub fn decode(bytes: &[u8]) -> Result<Rc<Self>, DecodeError> {
        Self::decode_in(bytes, &Memory::default())
    }
    fn decode_in(bytes: &[u8], memory: &Memory) -> Result<Rc<Self>, DecodeError> {
        Self::decode_key(bytes, sha256(bytes), memory)
    }
    pub(crate) fn decode_key(bytes: &[u8], key: Digest, memory: &Memory) -> Result<Rc<Self>, DecodeError> {
        if bytes.len() > MAX_ENCODED_BYTES {
            return Err(DecodeError::Limit);
        }
        let mut pixels = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            png::decode(bytes, key, memory)?
        } else {
            jpeg::decode(bytes, key, memory)?
        };
        pixels._allocation.resize(
            pixels.pixels.capacity() + std::mem::size_of::<Pixels>() + 2 * std::mem::size_of::<usize>(),
        );
        Ok(Rc::new(pixels))
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub pixels: Rc<Pixels>,
    pub natural_width: f64,
    pub natural_height: f64,
}

pub(crate) fn inspect(bytes: &[u8], memory: &Memory) -> Result<(u32, u32), DecodeError> {
    if bytes.len() > MAX_ENCODED_BYTES {
        return Err(DecodeError::Limit);
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png::inspect(bytes, memory)
    } else {
        jpeg::inspect(bytes, memory)
    }
}
