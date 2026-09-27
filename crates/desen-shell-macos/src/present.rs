//! Presenting frames without copying them whole: the layer shows one of a
//! few reused buffers (IOSurfaces), and each frame copies only what
//! changed into the buffer it goes to (09 §3.2 damage).
//!
//! A frame never goes to the buffer on screen, nor to one the window
//! server may still be reading while another is free. When every other
//! buffer is still in use, the frame goes to the one holding the oldest
//! frame: what the window server may still read of it can tear, where
//! skipping the frame would leave the screen stale until the next one.
//! A buffer that last held an older frame gets the damage of every frame
//! since then; when that is too much to know, or the size changed, the
//! whole frame.

#![forbid(unsafe_code)]

use std::collections::VecDeque;

use desen_shell::pixels::PixelRect;

/// The most buffers a view keeps.
pub const MAX_BUFFERS: usize = 3;

/// How many frames' damage is kept: a buffer that missed more frames
/// gets the whole frame.
const HISTORY: usize = 8;

/// More rectangles than this to copy become the whole frame.
const MAX_RECTS: usize = 32;

/// What to copy into a buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Copy {
    /// Every pixel.
    Full,
    /// Only these rectangles, in device px.
    Rects(Vec<PixelRect>),
}

/// The frames the buffers hold and the damage between them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DamagePlan {
    size: (u32, u32),
    /// The number of the last frame; frames count from 1.
    frame: u64,
    /// The damage of the last frames: (frame, rectangles).
    history: VecDeque<(u64, Vec<PixelRect>)>,
    /// The frame each buffer holds; 0 for none.
    held: Vec<u64>,
}

impl DamagePlan {
    pub fn new() -> Self {
        DamagePlan::default()
    }

    /// A new frame of `size` with `damage`. A new size makes every buffer
    /// stale; returns whether it did, so the platform makes new ones.
    pub fn frame(&mut self, size: (u32, u32), damage: &[PixelRect]) -> bool {
        let resized = size != self.size;
        if resized {
            self.size = size;
            self.history.clear();
            self.held.clear();
        }
        self.frame += 1;
        self.history.push_back((self.frame, damage.to_vec()));
        while self.history.len() > HISTORY {
            self.history.pop_front();
        }
        resized
    }

    /// The number of buffers the plan knows.
    pub fn buffers(&self) -> usize {
        self.held.len()
    }

    /// A new, empty buffer; returns its index.
    pub fn add_buffer(&mut self) -> usize {
        self.held.push(0);
        self.held.len() - 1
    }

    /// The buffer to write the new frame into: not `shown`, not `busy`,
    /// and holding the most recent frame of those, or `None` when every
    /// other one is busy.
    pub fn choose(&self, shown: Option<usize>, busy: impl Fn(usize) -> bool) -> Option<usize> {
        (0..self.held.len()).filter(|&i| Some(i) != shown && !busy(i)).max_by_key(|&i| self.held[i])
    }

    /// The buffer to write when every one but `shown` is busy: the one
    /// holding the oldest frame, which the window server has had the
    /// longest to finish reading. `None` with no other buffer.
    pub fn least_recent(&self, shown: Option<usize>) -> Option<usize> {
        (0..self.held.len()).filter(|&i| Some(i) != shown).min_by_key(|&i| self.held[i])
    }

    /// What buffer `index` needs to hold the new frame.
    pub fn copy_for(&self, index: usize) -> Copy {
        let held = self.held.get(index).copied().unwrap_or(0);
        if held == 0 || held >= self.frame {
            return if held == self.frame { Copy::Rects(Vec::new()) } else { Copy::Full };
        }
        // Every frame after the held one must still be in the history.
        let oldest = self.history.front().map_or(u64::MAX, |(frame, _)| *frame);
        if held + 1 < oldest {
            return Copy::Full;
        }
        let mut rects: Vec<PixelRect> = Vec::new();
        for (frame, damage) in &self.history {
            if *frame > held {
                rects.extend(damage.iter().copied().filter(|r| r.width > 0 && r.height > 0));
            }
        }
        let full = PixelRect { x: 0, y: 0, width: self.size.0, height: self.size.1 };
        if rects.len() > MAX_RECTS || rects.contains(&full) {
            return Copy::Full;
        }
        Copy::Rects(rects)
    }

    /// Buffer `index` now holds the new frame.
    pub fn filled(&mut self, index: usize) {
        if let Some(held) = self.held.get_mut(index) {
            *held = self.frame;
        }
    }
}

/// Copies `rect` of `src`, premultiplied RGBA8 rows of `width` px, into
/// `dst`, premultiplied BGRA8 rows of `dst_row` bytes: the byte order the
/// window server takes from a buffer. A rectangle reaching past either
/// buffer is clipped to it.
pub fn copy_bgra(src: &[u8], width: usize, dst: &mut [u8], dst_row: usize, rect: PixelRect) {
    if width == 0 {
        return;
    }
    let height = src.len() / (width * 4);
    let x0 = (rect.x as usize).min(width);
    let x1 = (rect.x as usize).saturating_add(rect.width as usize).min(width).min(dst_row / 4);
    let y0 = (rect.y as usize).min(height);
    let y1 = (rect.y as usize).saturating_add(rect.height as usize).min(height);
    if x0 >= x1 {
        return;
    }
    for y in y0..y1 {
        let Some(to) = dst.get_mut(y * dst_row + x0 * 4..y * dst_row + x1 * 4) else { return };
        let from = &src[(y * width + x0) * 4..(y * width + x1) * 4];
        for (d, s) in to.chunks_exact_mut(4).zip(from.chunks_exact(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = s[3];
        }
    }
}

/// Reads `dst`'s BGRA rows back as tightly packed RGBA: what a buffer
/// shows, in the frame's byte order.
pub fn read_bgra(dst: &[u8], width: usize, height: usize, dst_row: usize) -> Option<Vec<u8>> {
    if dst_row < width * 4 {
        return None;
    }
    let mut out = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let row = dst.get(y * dst_row..y * dst_row + width * 4)?;
        for p in row.chunks_exact(4) {
            out.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
        PixelRect { x, y, width, height }
    }

    #[test]
    fn a_new_buffer_and_a_new_size_take_the_whole_frame() {
        let mut plan = DamagePlan::new();
        assert!(plan.frame((10, 10), &[rect(0, 0, 10, 10)]));
        let a = plan.add_buffer();
        assert_eq!(plan.copy_for(a), Copy::Full);
        plan.filled(a);
        assert!(!plan.frame((10, 10), &[rect(1, 1, 2, 2)]));
        // A resize makes every buffer stale.
        assert!(plan.frame((20, 10), &[rect(0, 0, 20, 10)]));
        assert_eq!(plan.buffers(), 0);
    }

    #[test]
    fn a_buffer_gets_the_damage_of_every_frame_it_missed() {
        let mut plan = DamagePlan::new();
        plan.frame((100, 100), &[rect(0, 0, 100, 100)]);
        let (a, b) = (plan.add_buffer(), plan.add_buffer());
        plan.filled(a);
        // Frame 2 goes to b, which holds nothing yet.
        plan.frame((100, 100), &[rect(10, 10, 5, 5)]);
        assert_eq!(plan.choose(Some(a), |_| false), Some(b));
        assert_eq!(plan.copy_for(b), Copy::Full);
        plan.filled(b);
        // Frame 3 goes back to a, which missed frames 2 and 3.
        plan.frame((100, 100), &[rect(20, 20, 5, 5)]);
        assert_eq!(plan.choose(Some(b), |_| false), Some(a));
        assert_eq!(plan.copy_for(a), Copy::Rects(vec![rect(10, 10, 5, 5), rect(20, 20, 5, 5)]));
        plan.filled(a);
        // Frame 4 to b: only frames 3 and 4.
        plan.frame((100, 100), &[rect(30, 30, 5, 5)]);
        assert_eq!(plan.copy_for(b), Copy::Rects(vec![rect(20, 20, 5, 5), rect(30, 30, 5, 5)]));
        // The buffer that holds the frame needs nothing.
        plan.filled(b);
        assert_eq!(plan.copy_for(b), Copy::Rects(Vec::new()));
    }

    #[test]
    fn too_old_or_too_much_is_the_whole_frame() {
        let mut plan = DamagePlan::new();
        plan.frame((100, 100), &[]);
        let a = plan.add_buffer();
        plan.filled(a);
        for i in 0..HISTORY as u32 {
            plan.frame((100, 100), &[rect(i, i, 1, 1)]);
        }
        assert!(matches!(plan.copy_for(a), Copy::Rects(r) if r.len() == HISTORY));
        plan.frame((100, 100), &[rect(50, 50, 1, 1)]);
        assert_eq!(plan.copy_for(a), Copy::Full, "a frame it missed is no longer known");
        let mut plan = DamagePlan::new();
        plan.frame((100, 100), &[]);
        let a = plan.add_buffer();
        plan.filled(a);
        let many: Vec<PixelRect> = (0..=MAX_RECTS as u32).map(|i| rect(i, 0, 1, 1)).collect();
        plan.frame((100, 100), &many);
        assert_eq!(plan.copy_for(a), Copy::Full);
        plan.filled(a);
        plan.frame((100, 100), &[rect(0, 0, 100, 100)]);
        assert_eq!(plan.copy_for(a), Copy::Full, "full damage");
    }

    #[test]
    fn the_buffer_on_screen_and_busy_ones_are_never_written() {
        let mut plan = DamagePlan::new();
        plan.frame((4, 4), &[]);
        let (a, b, c) = (plan.add_buffer(), plan.add_buffer(), plan.add_buffer());
        plan.filled(b);
        assert_eq!(plan.choose(Some(a), |_| false), Some(b), "the freshest free one");
        assert_eq!(plan.choose(Some(b), |i| i == a), Some(c));
        assert_eq!(plan.choose(Some(b), |i| i != b), None);
        assert_eq!(plan.choose(None, |_| false), Some(b));
    }

    #[test]
    fn when_every_buffer_is_busy_the_one_shown_longest_ago_is_written() {
        let mut plan = DamagePlan::new();
        plan.frame((4, 4), &[]);
        let (a, b, c) = (plan.add_buffer(), plan.add_buffer(), plan.add_buffer());
        for buffer in [a, b, c] {
            plan.filled(buffer);
            plan.frame((4, 4), &[rect(0, 0, 1, 1)]);
        }
        // c is on screen, a and b are still read.
        assert_eq!(plan.choose(Some(c), |_| true), None);
        assert_eq!(plan.least_recent(Some(c)), Some(a));
        assert_eq!(plan.least_recent(Some(a)), Some(b), "never the one on screen");
        assert_eq!(DamagePlan::new().least_recent(None), None);
    }

    #[test]
    fn pixels_cross_as_bgra() {
        // 3 x 2 px of RGBA; the buffer's rows are 16 bytes.
        let src: Vec<u8> = (0..24).collect();
        let mut dst = vec![0u8; 16 * 2];
        copy_bgra(&src, 3, &mut dst, 16, rect(0, 0, 3, 2));
        assert_eq!(&dst[..12], &[2, 1, 0, 3, 6, 5, 4, 7, 10, 9, 8, 11]);
        assert_eq!(&dst[12..16], &[0, 0, 0, 0], "the row's padding stays");
        assert_eq!(read_bgra(&dst, 3, 2, 16).unwrap(), src);
        // Only the rectangle, clipped.
        let mut dst = vec![0u8; 16 * 2];
        copy_bgra(&src, 3, &mut dst, 16, rect(2, 1, 9, 9));
        assert_eq!(&dst[16 + 8..16 + 12], &[22, 21, 20, 23]);
        assert!(dst[..16 + 8].iter().all(|&b| b == 0));
        copy_bgra(&src, 3, &mut dst, 16, rect(7, 0, 1, 1));
        assert_eq!(read_bgra(&dst, 3, 2, 8), None, "rows shorter than the image");
    }
}
