//! Immutable original PNG/JPEG content. The value owns encoded bytes;
//! decoded pixel lifetimes belong to the renderer/resource catalog.
use crate::base::{
    bytes::Count,
    hash::WordSet,
    sha256::{Digest, sha256},
};
use crate::raster::DecodeError;
use std::rc::Rc;

#[derive(Clone)]
pub struct ImageRef(Rc<ImageData>);
struct ImageData {
    encoded: Vec<u8>,
    key: Digest,
    width: u32,
    height: u32,
}
impl ImageRef {
    /// Restoring and file.image use the same complete format validation and
    /// limits as package/fetched images. Metadata alone cannot create one.
    pub(crate) fn from_encoded(encoded: Vec<u8>) -> Result<Self, DecodeError> {
        let (width, height) = crate::raster::inspect(&encoded, &crate::base::memory::Memory::default())?;
        let key = sha256(&encoded);
        Ok(Self::validated(encoded, key, width, height))
    }
    pub(crate) fn validated(encoded: Vec<u8>, key: Digest, width: u32, height: u32) -> Self {
        Self(Rc::new(ImageData { encoded, key, width, height }))
    }
    pub fn width(&self) -> u32 {
        self.0.width
    }
    pub fn height(&self) -> u32 {
        self.0.height
    }
    pub fn encoded(&self) -> &[u8] {
        &self.0.encoded
    }
    pub(crate) fn content_key(&self) -> &Digest {
        &self.0.key
    }
    pub(crate) fn allocation(&self) -> usize {
        Rc::as_ptr(&self.0) as usize
    }
    pub(crate) fn holders(&self) -> usize {
        Rc::strong_count(&self.0)
    }
    fn allocated(&self) -> usize {
        2 * std::mem::size_of::<usize>() + std::mem::size_of::<ImageData>() + self.0.encoded.capacity()
    }
    pub(crate) fn heap_bytes(&self, count: Count, seen: &mut WordSet<usize>) -> usize {
        count.shared(self.allocation(), self.holders(), self.allocated(), seen).unwrap_or(0)
    }
    pub(crate) fn sole_bytes(&self) -> usize {
        if self.holders() == 1 { self.allocated() } else { 0 }
    }
}
impl PartialEq for ImageRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
            || (self.content_key() == other.content_key() && self.encoded() == other.encoded())
    }
}
impl std::fmt::Debug for ImageRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Image")
            .field("width", &self.width())
            .field("height", &self.height())
            .field("encoded_bytes", &self.encoded().len())
            .finish()
    }
}
