//! Pixel buffers: damage rectangles in whole pixels and the conversion from
//! the renderer's premultiplied RGBA8 to straight alpha, for platforms that
//! take straight alpha (a canvas `ImageData`).

#![forbid(unsafe_code)]

use desen_frame::{Rect, Size};

#[cfg(test)]
thread_local! {
    pub(super) static ALPHA_INSPECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static UNPREMULTIPLY_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The largest frame a shell allocates for, in bytes (1 GiB): larger sizes
/// cannot be addressed by a 32-bit module anyway.
pub const MAX_BUFFER_BYTES: usize = 1 << 30;

/// A rectangle of whole device pixels inside the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The byte length of an RGBA8 buffer of `size`, if it is allowed.
pub fn buffer_len(size: Size) -> Option<usize> {
    let pixels = usize::try_from(size.width).ok()?.checked_mul(usize::try_from(size.height).ok()?)?;
    let bytes = pixels.checked_mul(4)?;
    (bytes <= MAX_BUFFER_BYTES).then_some(bytes)
}

/// Rounds `rect` out to whole pixels and clamps it to `size`; `None` when
/// nothing of it is inside.
pub fn pixel_rect(rect: Rect, size: Size) -> Option<PixelRect> {
    let clamp = |v: f32, max: u32| -> u32 {
        if v.is_nan() || v <= 0.0 {
            0
        } else if v >= max as f32 {
            max
        } else {
            v as u32
        }
    };
    let x0 = clamp(rect.x.floor(), size.width);
    let y0 = clamp(rect.y.floor(), size.height);
    let x1 = clamp((rect.x + rect.width).ceil(), size.width);
    let y1 = clamp((rect.y + rect.height).ceil(), size.height);
    (x1 > x0 && y1 > y0).then_some(PixelRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 })
}

/// Converts one premultiplied pixel to straight alpha, rounding to nearest.
pub fn unpremultiply(p: [u8; 4]) -> [u8; 4] {
    #[cfg(test)]
    UNPREMULTIPLY_CALLS.with(|count| count.set(count.get() + 1));
    let a = p[3];
    match a {
        255 => p,
        0 => [0, 0, 0, 0],
        _ => {
            let a16 = u16::from(a);
            let channel = |c: u8| -> u8 {
                let v = (u16::from(c) * 255 + a16 / 2) / a16;
                v.min(255) as u8
            };
            [channel(p[0]), channel(p[1]), channel(p[2]), a]
        }
    }
}

/// Copies `rect` from the premultiplied `source` into `target` as straight
/// alpha. Both buffers are `width` pixels wide; rows outside either buffer
/// are skipped.
pub fn unpremultiply_rect(source: &[u8], target: &mut [u8], width: u32, rect: PixelRect) {
    let stride = width as usize * 4;
    for row in rect.y..rect.y.saturating_add(rect.height) {
        let start = row as usize * stride + rect.x as usize * 4;
        let end = start + rect.width as usize * 4;
        let (Some(from), Some(to)) = (source.get(start..end), target.get_mut(start..end)) else {
            continue;
        };
        if from.chunks_exact(4).all(|pixel| {
            #[cfg(test)]
            ALPHA_INSPECTIONS.with(|count| count.set(count.get() + 1));
            pixel[3] == 255
        }) {
            to.copy_from_slice(from);
            continue;
        }
        for (s, t) in from.chunks_exact(4).zip(to.chunks_exact_mut(4)) {
            t.copy_from_slice(&unpremultiply([s[0], s[1], s[2], s[3]]));
        }
    }
}

/// Presents a region, copying bytes when its alpha is known to be 255.
pub fn present_rect(source: &[u8], target: &mut [u8], width: u32, rect: PixelRect, opaque: bool) {
    if !opaque {
        unpremultiply_rect(source, target, width, rect);
        return;
    }
    let stride = width as usize * 4;
    for row in rect.y..rect.y.saturating_add(rect.height) {
        let start = row as usize * stride + rect.x as usize * 4;
        let end = start + rect.width as usize * 4;
        if let (Some(from), Some(to)) = (source.get(start..end), target.get_mut(start..end)) {
            to.copy_from_slice(from);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size { width: 100, height: 50 };

    #[test]
    fn damage_rounds_out_and_clamps() {
        let r = pixel_rect(Rect::new(1.5, 2.2, 3.0, 0.5), SIZE).unwrap();
        assert_eq!(r, PixelRect { x: 1, y: 2, width: 4, height: 1 });
        let r = pixel_rect(Rect::new(-10.0, -10.0, 1000.0, 1000.0), SIZE).unwrap();
        assert_eq!(r, PixelRect { x: 0, y: 0, width: 100, height: 50 });
        assert_eq!(pixel_rect(Rect::new(200.0, 0.0, 5.0, 5.0), SIZE), None);
        assert_eq!(pixel_rect(Rect::new(f32::NAN, 0.0, 5.0, 5.0), SIZE), None);
        assert_eq!(pixel_rect(Rect::new(3.0, 3.0, 0.0, 4.0), SIZE), None);
        assert_eq!(pixel_rect(Rect::new(0.0, 0.0, f32::INFINITY, 1.0), SIZE).map(|r| r.width), Some(100));
    }

    #[test]
    fn unpremultiplies_with_rounding() {
        assert_eq!(unpremultiply([10, 20, 30, 255]), [10, 20, 30, 255]);
        assert_eq!(unpremultiply([10, 20, 30, 0]), [0, 0, 0, 0]);
        assert_eq!(unpremultiply([64, 0, 128, 128]), [128, 0, 255, 128]);
        // Invalid premultiplied input (colour above alpha) saturates.
        assert_eq!(unpremultiply([200, 1, 1, 100]), [255, 3, 3, 100]);
    }

    #[test]
    fn converts_only_the_rect() {
        let width = 3;
        let source: Vec<u8> = [[50u8, 50, 50, 128]; 9].concat();
        let mut target = vec![0u8; 36];
        unpremultiply_rect(&source, &mut target, width, PixelRect { x: 1, y: 1, width: 2, height: 1 });
        let px = |i: usize| &target[i * 4..i * 4 + 4];
        assert_eq!(px(4), [100, 100, 100, 128]);
        assert_eq!(px(5), [100, 100, 100, 128]);
        assert_eq!(px(3), [0, 0, 0, 0]);
        assert_eq!(px(0), [0, 0, 0, 0]);
    }

    #[test]
    fn opaque_damage_rows_copy_without_pixel_conversion() {
        let width = 129usize;
        let stride = width * 4;
        let source: Vec<u8> = (0..width * 5)
            .flat_map(|i| {
                let row = i / width;
                let alpha = match row {
                    1 => (i % 256) as u8,
                    2 => 0,
                    _ => 255,
                };
                [(i * 17) as u8, (i * 31) as u8, (i * 47) as u8, alpha]
            })
            .take(stride * 4 + 24)
            .collect();
        let rect = PixelRect { x: 3, y: 0, width: 120, height: 7 };
        for length in [stride * 5, stride * 3 + 24] {
            let mut actual = vec![0x7e; length];
            let mut expected = actual.clone();
            for row in 0..7 {
                let start = row * stride + 12;
                let end = start + 480;
                let (Some(from), Some(to)) = (source.get(start..end), expected.get_mut(start..end)) else {
                    continue;
                };
                for (pixel, result) in from.chunks_exact(4).zip(to.chunks_exact_mut(4)) {
                    let alpha = u32::from(pixel[3]);
                    if alpha == 0 {
                        result.fill(0);
                    } else {
                        for channel in 0..3 {
                            result[channel] =
                                ((u32::from(pixel[channel]) * 255 + alpha / 2) / alpha).min(255) as u8;
                        }
                        result[3] = pixel[3];
                    }
                }
            }
            UNPREMULTIPLY_CALLS.with(|count| count.set(0));
            unpremultiply_rect(&source, &mut actual, width as u32, rect);
            assert_eq!(actual, expected, "mixed, transparent and missing rows remain exact");
            assert_eq!(
                UNPREMULTIPLY_CALLS.with(std::cell::Cell::get),
                240,
                "only the mixed and transparent rows need pixel conversion"
            );
        }
    }

    #[test]
    fn rejects_huge_buffers() {
        assert_eq!(buffer_len(Size { width: 2, height: 3 }), Some(24));
        assert_eq!(buffer_len(Size { width: u32::MAX, height: u32::MAX }), None);
        assert_eq!(buffer_len(Size { width: 65536, height: 65536 }), None);
    }
}

#[cfg(test)]
#[path = "opacity_tests.rs"]
mod opacity_tests;
