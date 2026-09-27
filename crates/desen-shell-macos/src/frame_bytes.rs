//! A frame as the image the window's layer shows: the exact bytes and the
//! `CGImageCreate` parameters. Quartz takes the renderer's premultiplied
//! RGBA8 as it is, so the bytes are a copy of the host's buffer.

#![forbid(unsafe_code)]

use desen_frame::Size;
use desen_shell::pixels::buffer_len;

/// `kCGImageAlphaPremultipliedLast`.
pub const ALPHA_PREMULTIPLIED_LAST: u32 = 1;
/// `kCGBitmapByteOrder32Big`: the four bytes in memory order.
pub const BYTE_ORDER_32_BIG: u32 = 4 << 12;
/// R, G, B, A in memory, colour premultiplied by alpha.
pub const BITMAP_INFO: u32 = ALPHA_PREMULTIPLIED_LAST | BYTE_ORDER_32_BIG;
pub const BITS_PER_COMPONENT: usize = 8;
pub const BITS_PER_PIXEL: usize = 32;

/// One frame's image.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameImage {
    pub width: usize,
    pub height: usize,
    pub bytes_per_row: usize,
    /// The layer's `contentsScale`: the density the frame was rendered at,
    /// so one point shows `scale` image pixels.
    pub scale: f64,
    pub bytes: Box<[u8]>,
}

impl FrameImage {
    /// The image of the host's last frame: `pixels` premultiplied RGBA8 of
    /// `size`, rendered at `density`. `None` for an empty frame, a buffer
    /// that does not match the size, or a density that is not positive.
    pub fn new(pixels: &[u8], size: Size, density: f64) -> Option<FrameImage> {
        let len = buffer_len(size)?;
        if len == 0 || pixels.len() != len || !(density.is_finite() && density > 0.0) {
            return None;
        }
        let width = usize::try_from(size.width).ok()?;
        let height = usize::try_from(size.height).ok()?;
        Some(FrameImage { width, height, bytes_per_row: width * 4, scale: density, bytes: pixels.into() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_image_is_the_host_buffer() {
        let pixels: Vec<u8> = (0..24).collect();
        let image = FrameImage::new(&pixels, Size { width: 3, height: 2 }, 2.0).unwrap();
        assert_eq!((image.width, image.height, image.bytes_per_row, image.scale), (3, 2, 12, 2.0));
        assert_eq!(&*image.bytes, &pixels[..]);
        assert_eq!(BITMAP_INFO, 0x4001);
        assert_eq!((BITS_PER_COMPONENT, BITS_PER_PIXEL), (8, 32));
    }

    #[test]
    fn mismatches_make_no_image() {
        let size = Size { width: 3, height: 2 };
        assert_eq!(FrameImage::new(&[0; 23], size, 1.0), None);
        assert_eq!(FrameImage::new(&[], Size { width: 0, height: 2 }, 1.0), None);
        assert_eq!(FrameImage::new(&[0; 24], size, 0.0), None);
        assert_eq!(FrameImage::new(&[0; 24], size, f64::NAN), None);
        assert_eq!(FrameImage::new(&[0; 4], Size { width: u32::MAX, height: u32::MAX }, 1.0), None);
    }
}
